//! Browser filesystem requests for the shared world menu.
use super::{Browser, Entry, FailureMode, Job, JobResult, Request};
use sc_client::{
    Page,
    Session,
};
use sc_sim::authority::edit as world_edit;
use sc_world::catalog::Catalog;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, path::Path};
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = requestWorldStorage)]
    fn request_storage(operation: &str);
    #[wasm_bindgen(js_namespace = window, js_name = takeWorldStorageResult)]
    fn take_result() -> Option<String>;
}

#[derive(Default)]
pub(super) struct Storage {
    pub pending: bool,
    pub ready: bool,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Operation<'a> {
    Directory {
        choose: bool,
    },
    Refresh,
    Load {
        profile: &'a Option<(String, bool, String, Option<String>)>,
        path: &'a Path,
    },
    Create {
        settings: &'a sc_world::world_browser::Settings,
        elapsed: u64,
    },
    EditPlayer {
        path: &'a Path,
    },
    Properties {
        path: &'a Path,
    },
    Apply {
        path: &'a Path,
        draft: &'a world_edit::Draft,
        edit: world_edit::Edit,
    },
    Delete {
        path: &'a Path,
    },
}

impl Storage {
    fn send(&mut self, operation: Operation) -> Result<(), String> {
        if !self.pending {
            let request = serde_json::to_string(&operation).map_err(|e| e.to_string())?;
            self.pending = true;
            request_storage(&request);
        }
        Ok(())
    }

    pub fn directory(&mut self, choose: bool) {
        // This call begins in the user's button activation, before async filesystem work.
        let _ = self.send(Operation::Directory { choose });
    }
}

#[derive(Deserialize)]
struct Response {
    ready: bool,
    result: Outcome,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Outcome {
    Entries {
        entries: Vec<Entry>,
        #[serde(default)]
        warning: String,
    },
    World {
        transport: u32,
    },
    PlayerSaved {
        draft: world_edit::Draft,
    },
    EditPlayer {
        draft: world_edit::Draft,
    },
    Properties {
        draft: world_edit::Draft,
    },
    Closed,
    Error {
        message: String,
    },
}

pub(super) fn poll(world: &mut World) -> Option<JobResult> {
    let data = take_result()?;
    let left_menu = matches!(
        world.resource::<Session>().page,
        Page::Home | Page::Multiplayer
    );
    let mut browser = world.resource_mut::<Browser>();
    browser.storage.pending = false;
    browser.dirty = true;
    let response: Response = match serde_json::from_str(&data) {
        Ok(response) => response,
        Err(error) => return Some(Err(error.to_string())),
    };
    browser.storage.ready = response.ready;
    if !response.ready {
        browser.install_entries(Vec::new());
    }
    Some(match response.result {
        Outcome::Entries {
            mut entries,
            warning,
        } => {
            Entry::sort(&mut entries);
            Ok(Job::Listed(Ok((entries, warning))))
        }
        Outcome::World { transport } => Ok(Job::WebWorld(transport)),
        Outcome::PlayerSaved { draft } => Ok(Job::PlayerSaved(draft)),
        Outcome::EditPlayer { draft } => Ok(Job::EditPlayer(draft)),
        Outcome::Properties { draft } => Ok(Job::Properties(draft)),
        Outcome::Closed => Ok(Job::Closed),
        Outcome::Error { .. } if left_menu => return None,
        Outcome::Error { message } => Err(message),
    })
}

pub(super) fn run(world: &mut World, request: Request) {
    let mut browser = world.resource_mut::<Browser>();
    let form = browser.form.clone();
    let return_to = match request {
        Request::Load(_, _) => Some(Page::Worlds),
        Request::Create => Some(Page::NewWorld),
        _ => None,
    };
    let failure_mode = request.failure_mode();
    let label = request.busy_key();
    let operation = match &request {
        Request::Refresh => Operation::Refresh,
        Request::Load(path, profile) => Operation::Load { path, profile },
        Request::Create => Operation::Create {
            settings: &form,
            elapsed: browser.started.elapsed().as_millis() as u64,
        },
        Request::EditPlayer(path) => Operation::EditPlayer { path },
        Request::Properties(path) => Operation::Properties { path },
        Request::Apply(draft, rules, _) => Operation::Apply {
            path: draft.path(),
            draft,
            edit: world_edit::Edit::World(rules.clone()),
        },
        Request::ApplyPlayer(draft, edit) => Operation::Apply {
            path: draft.path(),
            draft,
            edit: world_edit::Edit::Player(edit.clone()),
        },
        Request::Delete(entry) => Operation::Delete { path: &entry.path },
        _ => return,
    };
    match browser.storage.send(operation) {
        Ok(()) => {
            browser.worker_label = Some(label);
            browser.worker_failure_mode = failure_mode;
        }
        Err(error) => {
            if failure_mode == FailureMode::Open {
                browser.show_error_dialog(error);
            } else {
                browser.error = error;
            }
            if let Some(page) = return_to {
                super::frontend::fade_to(&mut world.resource_mut::<Session>(), page);
            }
        }
    }
}

thread_local! {
    static CATALOG: RefCell<Option<Catalog>> = const { RefCell::new(None) };
}

pub fn configure(catalog: Catalog) {
    CATALOG.set(Some(catalog));
}

pub fn describe(path: &str, modified: f64, bytes: f64, data: &str) -> Result<String, String> {
    serde_json::to_string(&Entry::browser(path, modified, bytes, data)).map_err(|e| e.to_string())
}

pub fn properties(path: &str, data: String) -> Result<String, String> {
    CATALOG.with_borrow(|catalog| {
        let draft = world_edit::draft(
            Path::new(path),
            data,
            catalog.as_ref().ok_or("Missing catalog")?,
        )?;
        serde_json::to_string(&draft).map_err(|e| e.to_string())
    })
}

pub fn prepare(draft: &str, edit: &str, before: String) -> Result<String, String> {
    let draft = serde_json::from_str(draft).map_err(|e| e.to_string())?;
    let edit = serde_json::from_str(edit).map_err(|e| e.to_string())?;
    CATALOG.with_borrow(|catalog| {
        let edit = world_edit::prepare(
            &draft,
            edit,
            None,
            before,
            catalog.as_ref().ok_or("Missing catalog")?,
        )?;
        serde_json::to_string(&edit).map_err(|e| e.to_string())
    })
}
