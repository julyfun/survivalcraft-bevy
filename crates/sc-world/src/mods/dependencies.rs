use super::*;

pub(super) fn topo_sort<T>(
    items: BTreeMap<String, T>,
    deps_of: impl Fn(&T) -> &[String],
    label: &str,
) -> Result<Vec<T>, String> {
    let mut indegree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, item) in &items {
        indegree.entry(id.clone()).or_insert(0);
        for dep in deps_of(item) {
            if !items.contains_key(dep) {
                return Err(format!("{label} '{id}' requires missing dependency '{dep}'"));
            }
            *indegree.entry(id.clone()).or_insert(0) += 1;
            dependents.entry(dep.clone()).or_default().push(id.clone());
        }
    }
    let mut ready: BTreeSet<String> = indegree
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(id, _)| id.clone())
        .collect();
    let mut ordered = Vec::with_capacity(items.len());
    let mut remaining = items;
    while let Some(id) = ready.pop_first() {
        if let Some(item) = remaining.remove(&id) {
            ordered.push(item);
        }
        if let Some(children) = dependents.remove(&id) {
            for child in children {
                if let Some(count) = indegree.get_mut(&child) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        ready.insert(child);
                    }
                }
            }
        }
    }
    if ordered.len() != indegree.len() {
        return Err(format!("Cyclic dependency detected among {label}s"));
    }
    Ok(ordered)
}

fn dependency_closure(
    id: &str,
    available: &BTreeMap<String, ModManifest>,
) -> (BTreeSet<String>, BTreeSet<String>, bool) {
    let mut resolved = BTreeSet::new();
    let mut missing = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut cyclic = false;

    fn dfs(
        current: &str,
        available: &BTreeMap<String, ModManifest>,
        resolved: &mut BTreeSet<String>,
        missing: &mut BTreeSet<String>,
        visiting: &mut BTreeSet<String>,
        visited: &mut BTreeSet<String>,
        cyclic: &mut bool,
    ) {
        if visited.contains(current) {
            return;
        }
        if !visiting.insert(current.to_owned()) {
            *cyclic = true;
            return;
        }
        let Some(manifest) = available.get(current) else {
            missing.insert(current.to_owned());
            visiting.remove(current);
            return;
        };
        resolved.insert(current.to_owned());
        for dep in &manifest.dependencies {
            dfs(dep, available, resolved, missing, visiting, visited, cyclic);
        }
        visiting.remove(current);
        visited.insert(current.to_owned());
    }

    dfs(
        id,
        available,
        &mut resolved,
        &mut missing,
        &mut visiting,
        &mut visited,
        &mut cyclic,
    );
    (resolved, missing, cyclic)
}

pub fn missing_dependencies(id: &str, available: &BTreeMap<String, ModManifest>) -> Vec<String> {
    let (_, missing, _) = dependency_closure(id, available);
    missing.into_iter().collect()
}

pub fn toggle_mod_with_deps(
    selected: &mut BTreeSet<String>,
    id: &str,
    available: &BTreeMap<String, ModManifest>,
) -> Result<(), String> {
    if selected.contains(id) {
        let mut removed: BTreeSet<String> = [id.to_owned()].into_iter().collect();
        loop {
            let mut added = false;
            for candidate in selected.iter() {
                if removed.contains(candidate) {
                    continue;
                }
                if let Some(manifest) = available.get(candidate)
                    && manifest.dependencies.iter().any(|dep| removed.contains(dep))
                {
                    removed.insert(candidate.clone());
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
        selected.retain(|entry| !removed.contains(entry));
        return Ok(());
    }
    if !available.contains_key(id) {
        return Err(format!("Unknown mod '{id}'"));
    }
    let (closure, missing, cyclic) = dependency_closure(id, available);
    if !missing.is_empty() {
        let list = missing.into_iter().collect::<Vec<_>>().join(", ");
        return Err(format!("Mod '{id}' is missing dependencies: {list}"));
    }
    if cyclic {
        return Err(format!("Cyclic dependency involving mod '{id}'"));
    }
    let next_count = selected.union(&closure).count();
    if next_count > MAX_SERVER_MODS {
        return Err(format!("Too many server mods (limit is {MAX_SERVER_MODS})"));
    }
    selected.extend(closure);
    Ok(())
}
