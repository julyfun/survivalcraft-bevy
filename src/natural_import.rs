//! Original Project.xml Spawn/Chunks import. Visit times retain their age relative to the imported world.
use crate::natural_population::{self, SavedChunk};
pub fn chunks(doc: &roxmltree::Document<'_>, original_age: f64) -> Result<Vec<SavedChunk>, String> {
    let Some(chunks) = doc
        .descendants()
        .find(|n| n.has_tag_name("Subsystems"))
        .into_iter()
        .flat_map(|n| n.children())
        .find(|n| n.has_tag_name("Values") && n.attribute("Name") == Some("Spawn"))
        .into_iter()
        .flat_map(|n| n.children())
        .find(|n| n.has_tag_name("Values") && n.attribute("Name") == Some("Chunks"))
    else {
        return Ok(Vec::new());
    };
    let mut result = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for node in chunks.children().filter(|n| n.has_tag_name("Values")) {
        let name = node
            .attribute("Name")
            .ok_or("Missing original spawn chunk point")?;
        let fields: Vec<_> = name.split(',').collect();
        if fields.len() != 2 {
            return Err("Invalid original spawn chunk point".into());
        }
        let key = [
            fields[0]
                .trim()
                .parse::<i32>()
                .map_err(|_| "Invalid spawn chunk X")?,
            fields[1]
                .trim()
                .parse::<i32>()
                .map_err(|_| "Invalid spawn chunk Z")?,
        ];
        if !seen.insert(key) {
            return Err("Duplicate original spawn chunk".into());
        }
        let get = |name| {
            node.children()
                .find(|n| n.has_tag_name("Value") && n.attribute("Name") == Some(name))
                .and_then(|n| n.attribute("Value"))
        };
        let spawned = match get("IsSpawned").ok_or("Missing original IsSpawned")? {
            s if s.eq_ignore_ascii_case("true") => true,
            s if s.eq_ignore_ascii_case("false") => false,
            _ => return Err("Invalid original IsSpawned".into()),
        };
        let visited = get("LastVisitedTime")
            .ok_or("Missing original visit time")?
            .parse::<f64>()
            .map_err(|_| "Invalid original visit time")?
            - original_age;
        if !visited.is_finite() {
            return Err("Non-finite original visit time".into());
        }
        let data = get("SpawnsData").unwrap_or_default().to_owned();
        natural_population::decode(&data)?;
        result.push(SavedChunk {
            key,
            spawned,
            visited,
            data,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural_import_scoped_chunks_relative_visit_age_and_checked_original_strings() {
        let xml = r#"<Project><Entities><Values Name="Spawn"><Values Name="Chunks"><Values Name="bad"/></Values></Values></Entities><Subsystems><Values Name="Spawn"><Values Name="Chunks"><Values Name="-1, 2"><Value Name="IsSpawned" Value="True"/><Value Name="LastVisitedTime" Value="900"/><Value Name="SpawnsData" Value="Cow_Brown,-0.1,65.2,40,True;Duck,1,65,34;"/></Values></Values></Values></Subsystems></Project>"#;
        let parse = |xml: &str| chunks(&roxmltree::Document::parse(xml).unwrap(), 1000.);
        let c = parse(xml).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].key, [-1, 2]);
        assert!(c[0].spawned);
        assert_eq!(c[0].visited, -100.);
        let d = natural_population::decode(&c[0].data).unwrap();
        assert!(d[0].constant);
        assert!(!d[1].constant);
        for (from, to) in [
            ("900", "NaN"),
            ("-1, 2", "0, x"),
            (r#"True"/>"#, r#"maybe"/>"#),
            ("-0.1,65.2,40", "NaN,65.2,40"),
        ] {
            assert!(parse(&xml.replace(from, to)).is_err());
        }
        assert!(parse("<Project/>").unwrap().is_empty());
    }
}
