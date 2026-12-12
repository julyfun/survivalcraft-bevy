use super::{
    AssetId, CachedPipelineId, Shader, ShaderCache, ShaderCacheError, ShaderDefVal, Source,
    canonical_wesl_path, is_module_not_found, wesl_definitions, wesl_module_path, wesl_options,
};
use alloc::borrow::Cow;
use alloc::sync::Arc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wesl::syntax::{ModulePath, PathOrigin};

/// Work for the browser's shader preprocessing worker.
pub struct WebShaderJob {
    /// Source snapshot to install before compiling the request, when it has changed.
    pub sources: Option<String>,
    /// Root module and variant definitions.
    pub request: String,
    revision: u32,
}

#[derive(Serialize, Deserialize)]
struct Request {
    package: Option<String>,
    path: Vec<String>,
    definitions: Vec<ShaderDefVal>,
}

#[derive(Serialize, Deserialize)]
struct Module<S> {
    source: S,
    display_name: S,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Compiled {
    pub(super) wgsl: String,
    pub(super) modules: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Failure {
    pub(super) missing_import: bool,
    pub(super) message: String,
}

pub(super) type CompileResponse = Result<Compiled, Failure>;

fn wire_error(error: serde_json::Error) -> ShaderCacheError {
    ShaderCacheError::ProcessShaderError(error.to_string())
}

impl<S, D> ShaderCache<S, D> {
    /// Prepare an uncached WESL shader without keeping the cache locked during preprocessing.
    pub fn web_shader_job(
        &mut self,
        pipeline: CachedPipelineId,
        id: AssetId<Shader>,
        definitions: &[ShaderDefVal],
    ) -> Result<Option<WebShaderJob>, ShaderCacheError> {
        let shader = self
            .shaders
            .get(&id)
            .ok_or(ShaderCacheError::ShaderNotLoaded(id))?;
        let data = self.data.entry(id).or_default();
        if !matches!(shader.source, Source::Wesl(_))
            || data.processed_shaders.contains_key(definitions)
        {
            return Ok(None);
        }
        let Some(path) = wesl_module_path(&shader.import_path) else {
            return Ok(None);
        };
        data.pipelines.insert(pipeline);
        let request = serde_json::to_string(&Request {
            package: match path.origin {
                PathOrigin::Package(package) => Some(package),
                _ => None,
            },
            path: path.components,
            definitions: wesl_definitions(
                &self.shaders,
                &self.import_path_shaders,
                id,
                definitions,
            )
            .cloned()
            .collect(),
        })
        .map_err(wire_error)?;
        let sources = if self.web_sources_sent {
            None
        } else {
            let sources: BTreeMap<_, _> = self
                .module_path_to_asset_id
                .iter()
                .filter_map(|(path, id)| {
                    self.shaders.get(id).map(|shader| {
                        (
                            path.to_string(),
                            Module {
                                source: shader.source.as_str(),
                                display_name: shader.path.as_str(),
                            },
                        )
                    })
                })
                .collect();
            let sources = serde_json::to_string(&sources).map_err(wire_error)?;
            self.web_sources_sent = true;
            Some(sources)
        };
        Ok(Some(WebShaderJob {
            sources,
            request,
            revision: self.web_revision,
        }))
    }

    /// Rejoin worker output with the ordinary cache and discard work from a stale shader snapshot.
    pub fn complete_web_shader(
        &mut self,
        pipeline: CachedPipelineId,
        id: AssetId<Shader>,
        definitions: &[ShaderDefVal],
        job: WebShaderJob,
        output: Option<String>,
    ) -> Result<Arc<S>, ShaderCacheError> {
        if self.web_revision != job.revision {
            return Err(ShaderCacheError::ShaderImportNotYetAvailable);
        }
        let Some(output) = output else {
            self.web_sources_sent = false;
            return self.get(pipeline, id, definitions);
        };
        let compiled = serde_json::from_str(&output).map_err(wire_error)?;
        self.get_inner(pipeline, id, definitions, Some(compiled))
    }
}

struct WorkerResolver<'a> {
    modules: &'a BTreeMap<String, Module<String>>,
    constants: &'a str,
}

impl wesl::Resolver for WorkerResolver<'_> {
    fn resolve_source(&self, path: &ModulePath) -> Result<Cow<'_, str>, wesl::error::ResolveError> {
        let path = self.canonical_path(path);
        if path.origin == PathOrigin::Package("constants".into()) && path.components.is_empty() {
            Ok(Cow::Borrowed(self.constants))
        } else {
            self.modules
                .get(&path.to_string())
                .map(|module| Cow::Borrowed(module.source.as_str()))
                .ok_or_else(|| {
                    wesl::error::ResolveError::ModuleNotFound(
                        path,
                        "no shader registered for this module path".into(),
                    )
                })
        }
    }

    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        canonical_wesl_path(path)
    }

    fn display_name(&self, path: &ModulePath) -> Option<String> {
        self.modules
            .get(&self.canonical_path(path).to_string())
            .map(|module| module.display_name.clone())
    }
}

thread_local! {
    static MODULES: std::cell::RefCell<BTreeMap<String, Module<String>>> = const {
        std::cell::RefCell::new(BTreeMap::new())
    };
}

/// Run WESL preprocessing inside a browser worker with its own Wasm instance.
pub fn compile_web_shader(sources: Option<String>, request: &str) -> Result<String, String> {
    let request: Request = serde_json::from_str(request).map_err(|error| error.to_string())?;
    let (options, constants) = wesl_options(&request.definitions);
    let path = ModulePath {
        origin: request
            .package
            .map_or(PathOrigin::Absolute, PathOrigin::Package),
        components: request.path,
    };
    MODULES.with(|modules| {
        // Own each snapshot once, and borrow it across all requests using that snapshot.
        if let Some(sources) = sources {
            modules.replace(serde_json::from_str(&sources).map_err(|error| error.to_string())?);
        }
        let modules = modules.borrow();
        let resolver = WorkerResolver {
            modules: &modules,
            constants: &constants,
        };
        let result: CompileResponse = wesl::compile(&path, &options, &resolver)
            .map(|compiled| Compiled {
                wgsl: compiled.to_string(),
                modules: compiled
                    .modules
                    .iter()
                    .map(|module| canonical_wesl_path(&module.path).to_string())
                    .collect(),
            })
            .map_err(|error| Failure {
                missing_import: is_module_not_found(&error),
                message: error.diagnostic().render_plain(),
            });
        serde_json::to_string(&result).map_err(|error| error.to_string())
    })
}
