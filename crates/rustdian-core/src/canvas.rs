//! Boards with cards and lines, in the open JSON Canvas format.

use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

/// Halves go up, as in the original, also when the places of the screen add some dust.
pub fn whole(value: f64) -> f64 {
    (value + 0.5 + 1e-6).floor()
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(default)]
    pub nodes: Vec<CanvasNode>,
    #[serde(default)]
    pub edges: Vec<CanvasEdge>,
    /// What other programs wrote.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CanvasNode {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(serialize_with = "as_integer")]
    pub x: f64,
    #[serde(serialize_with = "as_integer")]
    pub y: f64,
    #[serde(serialize_with = "as_integer")]
    pub width: f64,
    #[serde(serialize_with = "as_integer")]
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The picture of a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// `ratio` or `repeat`; otherwise it covers the group.
    #[serde(default, rename = "backgroundStyle", skip_serializing_if = "Option::is_none")]
    pub background_style: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasEdge {
    pub id: String,
    pub from_node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_side: Option<CanvasSide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_end: Option<String>,
    pub to_node: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_side: Option<CanvasSide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanvasSide {
    Top,
    Right,
    Bottom,
    Left,
}

/// The format asks for integers.
fn as_integer<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_i64(whole(*value) as i64)
}

impl Canvas {
    pub fn parse(text: &str) -> Result<Self, serde_json::Error> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str(text)
    }

    /// One card or line per row, which keeps the changes of a file short.
    pub fn to_text(&self) -> Result<String, serde_json::Error> {
        fn rows<T: Serialize>(items: &[T]) -> Result<String, serde_json::Error> {
            let rows = items.iter().map(serde_json::to_string).collect::<Result<Vec<_>, _>>()?;
            Ok(if rows.is_empty() { "[]".into() } else { format!("[\n\t\t{}\n\t]", rows.join(",\n\t\t")) })
        }
        let mut text = format!("{{\n\t\"nodes\":{},\n\t\"edges\":{}", rows(&self.nodes)?, rows(&self.edges)?);
        for (key, value) in &self.rest {
            text.push_str(&format!(",\n\t{}:{value}", Value::from(key.as_str())));
        }
        text.push_str("\n}");
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_keeps_what_it_does_not_know() {
        let text = "{\n\t\"nodes\":[\n\t\t{\"id\":\"a\",\"type\":\"text\",\"text\":\"Hola\",\"x\":-3,\"y\":0,\"width\":250,\"height\":60,\"rara\":[1]}\n\t],\n\t\"edges\":[\n\t\t{\"id\":\"e\",\"fromNode\":\"a\",\"fromSide\":\"right\",\"toNode\":\"a\",\"toSide\":\"top\"}\n\t],\n\t\"otra\":{\"b\":2}\n}";
        assert_eq!(Canvas::parse(text).unwrap().to_text().unwrap(), text);
        assert_eq!(Canvas::parse("").unwrap(), Canvas::default());
        assert!(Canvas::parse("{\"nodes\":3}").is_err());
    }
}
