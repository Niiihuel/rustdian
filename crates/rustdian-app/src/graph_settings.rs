//! The graph's settings, stored in the vault with the names Obsidian gives them.

use std::path::Path;

use super::*;

const FILE: &str = ".obsidian/graph.json";

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct GraphSettings {
    #[serde(flatten)]
    options: GraphOptions,
    #[serde(rename = "centerStrength")]
    center: f32,
    #[serde(rename = "repelStrength")]
    repel: f32,
    #[serde(rename = "linkStrength")]
    link: f32,
    #[serde(rename = "linkDistance")]
    distance: f32,
    #[serde(rename = "collapse-filter")]
    filters_closed: bool,
    #[serde(rename = "collapse-color-groups")]
    groups_closed: bool,
    #[serde(rename = "collapse-display")]
    display_closed: bool,
    #[serde(rename = "collapse-forces")]
    forces_closed: bool,
    scale: f32,
    close: bool,
}

impl Default for GraphSettings {
    fn default() -> Self {
        let Forces([center, repel, link, distance]) = Forces::default();
        Self {
            options: GraphOptions::default(),
            center,
            repel,
            link,
            distance,
            filters_closed: true,
            groups_closed: true,
            display_closed: true,
            forces_closed: true,
            scale: 1.0,
            close: false,
        }
    }
}

impl GraphView {
    pub fn settings(&self) -> serde_json::Value {
        let Forces([center, repel, link, distance]) = self.forces;
        let [filters, groups, display, forces] = self.sections;
        serde_json::json!(GraphSettings {
            options: self.options.clone(),
            center,
            repel,
            link,
            distance,
            filters_closed: !filters,
            groups_closed: !groups,
            display_closed: !display,
            forces_closed: !forces,
            scale: self.camera.target,
            close: !self.controls_open,
        })
    }

    pub fn restore(&mut self, settings: serde_json::Value, cx: &mut Context<Self>) {
        let Ok(settings) = serde_json::from_value::<GraphSettings>(settings) else {
            return;
        };
        let mut options = settings.options;
        options.depth = options.depth.clamp(1, 5);
        options.text_fade = options.text_fade.clamp(-3.0, 3.0);
        options.node_size = options.node_size.clamp(0.1, 5.0);
        options.link_width = options.link_width.clamp(0.1, 5.0);
        self.options = options;
        self.forces = Forces([settings.center, settings.repel, settings.link, settings.distance]);
        for force in Force::ALL {
            let (_, _, min, max) = force.spec();
            self.forces.0[force as usize] = self.forces.0[force as usize].clamp(min, max);
        }
        self.sections =
            [settings.filters_closed, settings.groups_closed, settings.display_closed, settings.forces_closed]
                .map(|closed| !closed);
        self.controls_open = !settings.close;
        self.camera.target = settings.scale.clamp(MIN_ZOOM, MAX_ZOOM);
        self.camera.zoom = self.camera.target;
        self.refresh(cx);
        self.reheat();
    }

    /// Follows the settings of the vault at `root` from now on.
    pub fn keep_in(&mut self, root: &Path, cx: &mut Context<Self>) {
        let file = root.join(FILE);
        if let Ok(settings) = read(&file) {
            self.restore(settings, cx);
        }
        self.file = Some(file);
    }

    pub(super) fn save_soon(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.file.clone() else {
            return;
        };
        self.saving = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            let Ok(settings) = view.read_with(cx, |view, _| view.settings()) else {
                return;
            };
            if let Err(error) = write(&file, settings) {
                eprintln!("No se pudo guardar {}: {error}", file.display());
            }
        }));
    }
}

fn read(file: &Path) -> std::io::Result<serde_json::Value> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(serde_json::json!({})),
        Err(error) => Err(error),
    }
}

/// Keeps what other programs added. A file that cannot be understood is left alone.
fn write(file: &Path, settings: serde_json::Value) -> std::io::Result<()> {
    let mut stored = read(file)?;
    let (Some(stored_), Some(settings)) = (stored.as_object_mut(), settings.as_object()) else {
        return Err(std::io::Error::other("no contiene un objeto JSON"));
    };
    let shared = settings.iter().filter(|(key, _)| !key.starts_with("local"));
    stored_.extend(shared.map(|(key, value)| (key.clone(), value.clone())));
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(file, serde_json::to_string_pretty(&stored)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_original_file_and_keeps_unknown_keys() {
        let text = r#"{"search":"-path:x","showTags":true,"showOrphans":false,"collapse-filter":false,
            "colorGroups":[{"query":"inicio","color":{"a":1,"rgb":14701138}}],"repelStrength":12.5,"scale":2,"close":true}"#;
        let settings: GraphSettings = serde_json::from_str(text).unwrap();
        assert_eq!((settings.options.query.as_str(), settings.options.tags, settings.options.orphans), ("-path:x", true, false));
        assert_eq!(settings.options.groups[0].color.rgb, 0xe05252);
        assert_eq!((settings.repel, settings.scale, settings.link, settings.options.node_size), (12.5, 2.0, 1.0, 1.0));
        assert!(settings.close && !settings.filters_closed && settings.groups_closed);

        let file = std::env::temp_dir().join(format!("rustdian-graph-settings-{}.json", std::process::id()));
        std::fs::write(&file, r#"{"ajeno":1,"scale":9}"#).unwrap();
        write(&file, serde_json::json!(settings)).unwrap();
        let stored = read(&file).unwrap();
        std::fs::write(&file, "{roto").unwrap();
        let broken = write(&file, serde_json::json!({}));
        let left = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!((stored["ajeno"].as_i64(), stored["scale"].as_f64(), stored.get("localJumps")), (Some(1), Some(2.0), None));
        assert!(broken.is_err() && left == "{roto");
    }
}
