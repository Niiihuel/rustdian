use std::fs;
use std::path::Path;

use super::*;
use crate::{LinkPathFormat, SortOrder, scan_vault};

#[test]
fn parses_targets_aliases_and_original_utf8_ranges() {
    let source = "ñ 🦀 [[nota]] y [[ ruta/Ética | mi alias ]] [[ ]] [[sin cierre";
    let links = parse_wikilinks(source);
    assert_eq!(
        links,
        [
            Wikilink {
                range: 8..16,
                target: "nota".into(),
                alias: None,
            },
            Wikilink {
                range: 19..47,
                target: "ruta/Ética".into(),
                alias: Some("mi alias".into()),
            },
        ]
    );
    assert_eq!(
        &source[links[1].range.clone()],
        "[[ ruta/Ética | mi alias ]]"
    );
}

#[test]
fn ignores_wikilinks_in_markdown_code_and_frontmatter() {
    let source = concat!(
        "---\r\nkey: '[[metadata]]'\r\n---\r\n",
        "~~~md\n[[fence]]\n~~~\n",
        "> ````\n> [[quoted fence]]\n> ````\n\n",
        "    [[indent]]\n\n",
        "``a ` [[inline]]\nmultiline`` `[[inline2]]` [[body]] `unmatched [[visible]]\n",
        "```\n[[unclosed fence]]",
    );
    let links = parse_wikilinks(source);
    assert_eq!(
        links
            .iter()
            .map(|link| (&source[link.range.clone()], link.target.as_str()))
            .collect::<Vec<_>>(),
        [("[[body]]", "body"), ("[[visible]]", "visible")]
    );
}

#[test]
fn decodes_ordered_yaml_values_without_rewriting_source() {
    let source = concat!(
        "\u{feff}---\r\nz: |\r\n  long\r\n  text\r\n",
        "a: &labels [one, 'two: three']\r\ncopy: *labels\r\n",
        "number: 2.5\r\nflag: false\r\nother: {empty: null}\r\n...\r\n",
        "ñ [[body]]",
    );
    let parsed = parse_frontmatter(source).unwrap().unwrap();
    assert_eq!(parsed.span, 0..source.find("ñ [[body]]").unwrap());
    let keys = parsed
        .properties
        .iter()
        .map(|p| p.key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(keys, ["z", "a", "copy", "number", "flag", "other"]);
    let value = |i: usize| &parsed.properties[i].value;
    assert_eq!(value(0).as_str(), Some("long\ntext\n"));
    assert_eq!(
        value(1).as_sequence().unwrap()[1].as_str(),
        Some("two: three")
    );
    assert_eq!(value(2), value(1));
    assert_eq!(value(3).as_f64(), Some(2.5));
    assert_eq!(value(4).as_bool(), Some(false));
    assert!(value(5)["empty"].is_null());
    let links = parse_wikilinks(source);
    assert_eq!(&source[links[0].range.clone()], "[[body]]");
}

#[test]
fn invalid_or_absent_frontmatter_is_not_a_renderable_span() {
    assert_eq!(
        parse_frontmatter("# Title\n---\nkey: value\n---").unwrap(),
        None
    );
    let empty = parse_frontmatter("---\n# empty\n---").unwrap().unwrap();
    assert!(empty.properties.is_empty());
    assert_eq!(empty.span, 0..15);
    let invalid = "---\nkey: [oops [[hidden]]\n---\n[[body]]";
    assert!(matches!(
        parse_frontmatter(invalid),
        Err(FrontmatterError::InvalidYaml(_))
    ));
    assert_eq!(parse_wikilinks(invalid)[0].target, "body");
    assert!(matches!(
        parse_frontmatter("---\n- item\n---"),
        Err(FrontmatterError::InvalidProperties)
    ));
    assert!(matches!(
        parse_frontmatter("---\na: 1\na: 2\n---"),
        Err(FrontmatterError::InvalidYaml(_))
    ));
    assert!(matches!(
        parse_frontmatter("---\na: 1"),
        Err(FrontmatterError::Unterminated)
    ));
}

#[test]
fn rebuilds_resolves_and_queries_a_directed_graph_from_the_supplied_tree() {
    let vault = tempfile::tempdir().unwrap();
    let root = vault.path();
    fs::create_dir(root.join("dir")).unwrap();
    fs::write(root.join("Note.md"), "[[src]]").unwrap();
    fs::write(root.join("dir/Note.md"), "").unwrap();
    fs::write(root.join("Unlinked.md"), "").unwrap();
    fs::write(
        root.join("src.md"),
        "# Start\n[[dir/Note|alias]] [[missing]]\n[[Note]]\n[[dir/Note.md]]",
    )
    .unwrap();
    let tree = scan_vault(root, SortOrder::NameAsc, true).unwrap();
    fs::write(root.join("missing.md"), "").unwrap();

    let index = KnowledgeIndex::rebuild(&tree).unwrap();
    let source = root.join("src.md");
    let target = root.join("dir/Note.md");
    assert_eq!(index.resolve("dir/Note").unwrap().path, target);
    assert_eq!(index.resolve("/Note").unwrap().path, root.join("Note.md"));
    // Of two with the same name, the one with that path; else the nearest and the shortest path.
    assert_eq!(index.resolve("Note").unwrap().path, root.join("Note.md"));
    assert!(index.resolve("bad/Unlinked").is_none());
    assert!(index.resolve("missing").is_none());
    assert_eq!(
        index
            .suggest("note", 2)
            .iter()
            .map(|n| n.relative_path.as_path())
            .collect::<Vec<_>>(),
        [Path::new("Note.md"), Path::new("dir/Note.md")]
    );
    assert!(index.suggest("", 0).is_empty());
    for note in index.suggest("note", 2) {
        let link = index.format_link_target(note, None, LinkPathFormat::Shortest).unwrap();
        assert_eq!(index.resolve(&link), Some(note));
    }

    let outgoing = index.outgoing(&source);
    assert_eq!(outgoing.len(), 4);
    assert_eq!(outgoing[0].link.alias.as_deref(), Some("alias"));
    assert_eq!(outgoing[0].line_number, 1);
    assert_eq!(outgoing[0].line_text, "[[dir/Note|alias]] [[missing]]");
    assert_eq!(outgoing[0].resolved_path.as_deref(), Some(target.as_path()));
    assert!(outgoing[1].resolved_path.is_none());
    assert_eq!(outgoing[2].resolved_path, Some(root.join("Note.md")));
    assert_eq!(outgoing[3].resolved_path.as_deref(), Some(target.as_path()));
    let incoming = index.incoming(&target);
    assert_eq!(incoming.len(), 1);
    assert_eq!(incoming[0].source.path, source);
    assert_eq!(incoming[0].mentions, [&outgoing[0], &outgoing[3]]);
    assert_eq!(index.incoming(&root.join("Note.md")).len(), 1);

    let snapshot = index.snapshot();
    assert_eq!(
        snapshot
            .nodes
            .iter()
            .map(|n| n.label.as_str())
            .collect::<Vec<_>>(),
        ["Note", "Unlinked", "Note", "src"]
    );
    assert_eq!(
        snapshot.edges,
        [
            GraphEdge {
                source: root.join("Note.md"),
                target: source.clone()
            },
            GraphEdge {
                source: source.clone(),
                target: root.join("Note.md")
            },
            GraphEdge {
                source: source.clone(),
                target: target.clone()
            },
        ]
    );
    let rebuilt = KnowledgeIndex::rebuild(&[]).unwrap();
    assert_eq!(rebuilt.snapshot(), GraphSnapshot::default());
    assert!(rebuilt.incoming(&target).is_empty());
    assert!(rebuilt.outgoing(&source).is_empty());
    assert!(rebuilt.resolve("dir/Note").is_none());
}

/// The expected values are what `getLinkpathDest` and `fileToLinktext` of the original give.
#[test]
fn a_repeated_name_means_the_nearest_file() {
    let vault = tempfile::tempdir().unwrap();
    let root = vault.path();
    for folder in ["a/b", "cc"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    for file in ["a/N.md", "a/b/N.md", "cc/N.md", "cc/S.md", "S0.md"] {
        fs::write(root.join(file), "").unwrap();
    }
    let (tree, files) = crate::scan_vault_with_inventory(root, SortOrder::NameAsc, true, false).unwrap();
    let index = KnowledgeIndex::rebuild_with_inventory(&tree, &files).unwrap();
    let all = |source: &str, target: &str| {
        let found = index.candidates(Some(&root.join(source)), target);
        found.iter().map(|note| note.relative_path.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(all("S0.md", "N"), "a/N.md cc/N.md a/b/N.md");
    assert_eq!(all("cc/S.md", "n.MD"), "cc/N.md a/N.md a/b/N.md");
    assert_eq!(all("cc/S.md", "b/N#x"), "a/b/N.md");
    assert_eq!(all("a/b/N.md", "../N"), "a/N.md");
    assert_eq!(all("cc/S.md", "./../a/N"), "a/N.md");
    assert_eq!(all("cc/S.md", "/N"), "");
    let note = index.resolve("a/N").unwrap();
    let write = |source: &str, format| index.format_link_target(note, Some(&root.join(source)), format).unwrap();
    assert_eq!(write("cc/S.md", LinkPathFormat::Shortest), "a/N");
    assert_eq!(write("cc/S.md", LinkPathFormat::Absolute), "a/N");
    let new = NoteNode { path: root.join("a/Z.md"), relative_path: "a/Z.md".into(), label: String::new() };
    assert_eq!(index.format_link_target(&new, None, LinkPathFormat::Shortest).as_deref(), Some("Z"));
    assert_eq!(write("cc/S.md", LinkPathFormat::Relative), "../a/N");
    assert_eq!(write("a/b/N.md", LinkPathFormat::Relative), "../N");
    assert_eq!(write("a/N.md", LinkPathFormat::Relative), "N");
}

#[test]
fn inventory_keeps_attachment_targets_distinct_and_indexes_properties() {
    let vault = tempfile::tempdir().unwrap();
    let root = vault.path();
    fs::create_dir(root.join("Assets")).unwrap();
    fs::write(root.join("Assets/diagram.png"), "").unwrap();
    fs::write(
        root.join("Plan.md"),
        "---\naliases: [Roadmap]\ntags: [planning]\n---\n# Start\n[[#Start]] [[diagram.png]] #active\n`#ignored`",
    )
    .unwrap();
    let (tree, files) = crate::scan_vault_with_inventory(root, SortOrder::NameAsc, true, false).unwrap();
    let index = KnowledgeIndex::rebuild_with_inventory(&tree, &files).unwrap();
    let note = root.join("Plan.md");
    let attachment = root.join("Assets/diagram.png");

    assert_eq!(
        index.outgoing(&note)[0].resolved_path.as_deref(),
        Some(note.as_path())
    );
    assert_eq!(
        index.outgoing(&note)[1].resolved_path.as_deref(),
        Some(attachment.as_path())
    );
    assert_eq!(index.incoming(&attachment)[0].mentions, [&index.outgoing(&note)[1]]);
    assert_eq!(
        index.tags(&note).collect::<Vec<_>>(),
        ["active", "planning"]
    );
    assert_eq!(index.suggest("Roadmap", 1)[0].path, note);
    assert_eq!(index.suggest("diagram", 1)[0].path, attachment);
    assert_eq!(index.snapshot().nodes.len(), 1);
}

#[test]
fn edited_properties_round_trip_with_delimiters_and_source_order() {
    let properties = [
        Property {
            key: "title".into(),
            value: PropertyValue::String("a: b".into()),
        },
        Property {
            key: "done".into(),
            value: PropertyValue::Bool(true),
        },
    ];
    let header = format_frontmatter(&properties, true, true).unwrap();
    assert!(header.starts_with("\u{feff}---\r\n"));
    let source = format!("{header}body");
    let parsed = parse_frontmatter(&source).unwrap().unwrap();
    assert_eq!(parsed.properties, properties);
    assert_eq!(&source[parsed.span.end..], "body");
}

#[test]
fn frontmatter_is_written_in_the_measured_layout() {
    let source = "---\nnulo:\nvacia: []\nlista:\n  - \"a: b\"\n  - \"[[Beta]]\"\n  - |-\n    línea\n    segunda\n  - 1\n  - true\n  - \nsi: \"true\"\nnum: \"42\"\nfecha: 2026-01-15\nhora: 2026-01-15T09:30:00\nmapa:\n  a: 1\n  b:\n    - 1\n    - 2\n  c: {}\n\"clave rara: x\": v\ndecimal: 1.5\ntexto: \"con # almohadilla\"\nesp: \" borde \"\nnada: \"\"\nguion: \"- x\"\ntilde: \"~\"\narroba: \"@a\"\npct: 50%\ncom: it's\ndq: di \"x\"\n---\n";
    let read = parse_frontmatter(source).unwrap().unwrap().properties;
    assert_eq!(format_frontmatter(&read, false, false).unwrap(), source);

    // Shapes the layout does not cover must still survive a round trip.
    let odd = "---\na: [[1, 2], {b: 1}]\nb: \"x\\n\"\nc: \" x\\ny\"\nd: \"x\\r\\ny\"\ne: \"\\u0007\"\n\"null\": \"a\\tb\"\nf: !etiqueta x\n---\n";
    let read = parse_frontmatter(odd).unwrap().unwrap().properties;
    let written = format_frontmatter(&read, false, false).unwrap();
    assert_eq!(parse_frontmatter(&written).unwrap().unwrap().properties, read);
}

#[test]
fn mention_snippets_match_the_measured_text() {
    let words: String = (1..=40).map(|i| format!("p{i:02} ")).collect();
    let text = format!(
        "Dos [[Inicio]] en una [[Inicio]] y Inicio con Inicio.\n\nprimera\nsegunda {words}[[Inicio]] {words} fin\ntercera\n\n- item uno\n  - sub [[Inicio]]\n  - otro\n"
    );
    let links: Vec<_> = parse_wikilinks(&text).into_iter().map(|link| link.range).collect();
    let show = |marks: &[std::ops::Range<usize>], full, extra| {
        let (text, marks) = mention_snippet(&text, marks, full, extra);
        assert!(marks.iter().all(|mark| text[mark.clone()].contains("Inicio")));
        text
    };
    assert_eq!(show(&links[..2], false, (0, 0)), "Dos [[Inicio]] en una [[Inicio]] y Inicio con Inicio.");
    let cropped = show(&links[2..3], false, (0, 0));
    assert!(cropped.starts_with("...p16 ") && cropped.ends_with(" p25..."), "{cropped}");
    let full = show(&links[2..3], true, (0, 0));
    assert!(full.starts_with("primera\nsegunda p01") && full.ends_with("fin\ntercera"));
    assert_eq!(show(&links[3..], false, (0, 0)), "  - sub [[Inicio]]");
    assert_eq!(show(&links[3..], false, (0, 1)), "  - sub [[Inicio]]\n  - otro");
    assert_eq!(show(&links[3..], false, (1, 1)), "- item uno\n  - sub [[Inicio]]\n  - otro");
    assert!(show(&links[3..], false, (9, 9)).starts_with("Dos "));

    let loose = unlinked_mentions(&text, &["Inicio", "nada"]);
    assert_eq!(loose.len(), 2);
    assert_eq!(show(&[loose[0].0.clone()], false, (0, 0)), "Dos [[Inicio]] en una [[Inicio]] y Inicio con Inicio.");
    assert!(unlinked_mentions("Inicios preinicio", &["inicio"]).is_empty());
}

#[test]
fn blocks_are_read_and_named() {
    let note = "---\na: 1\n---\n# Uno\ntexto **con** [[Beta|idea]] ^b1\n\n- [ ] tarea\n- otra\n\n```\nx\n\ny\n```\n\n## Dos\n\n^dos\n";
    let blocks = super::note_blocks(note);
    let seen: Vec<_> = blocks.iter().map(|b| (b.text.as_str(), b.id.as_deref(), b.heading)).collect();
    assert_eq!(seen, [
        ("# Uno", None, Some(1)),
        ("texto con idea", Some("b1"), None),
        ("tarea", None, None),
        ("otra", None, None),
        ("```\nx\n\ny\n```", None, None),
        ("## Dos", Some("dos"), Some(2)),
    ]);
    let notes = super::note_blocks("Uno[^1] y dos[^9] [^ no\n\n[^1]: primera [[Beta]]\n[^2]: otra");
    assert_eq!(notes.iter().map(|block| block.text.as_str()).collect::<Vec<_>>(), ["Uno y dos9 [^ no", "primera Beta", "otra"]);
    let named = super::insert_block_id(note, &blocks[2], "ab");
    assert!(named.contains("- [ ] tarea ^ab\n- otra"));
    let named = super::insert_block_id(note, &blocks[0], "ab");
    assert!(named.contains("# Uno\n\n^ab\ntexto"));
}

#[test]
fn canvases_link_are_searched_and_follow_what_moves() {
    let vault = tempfile::tempdir().unwrap();
    let root = vault.path();
    fs::write(root.join("Una.md"), "hola").unwrap();
    let board = |note: &str| {
        let texts = format!(r#"{{"id":"a","type":"text","text":"primera","x":0,"y":0,"width":9,"height":9}},{{"id":"b","type":"text","text":"ver [[{note}|x]] ya","x":0,"y":0,"width":9,"height":9}}"#);
        format!(r#"{{"nodes":[{texts},{{"id":"c","type":"file","file":"{note}.md","subpath":"\#uno","x":0,"y":0,"width":9,"height":9}},{{"id":"d","type":"file","file":"No.md","x":0,"y":0,"width":9,"height":9}}],"edges":[]}}"#).replace("\\#", "#")
    };
    fs::write(root.join("Lienzo.canvas"), board("Una")).unwrap();
    let index = || {
        let (tree, files) = crate::scan_vault_with_inventory(root, SortOrder::default(), true, true).unwrap();
        KnowledgeIndex::rebuild_with_inventory(&tree, &files).unwrap()
    };
    let before = index();
    let found = before.incoming(&root.join("Una.md"));
    assert_eq!(found.iter().map(|links| links.mentions.len()).collect::<Vec<_>>(), [2]);
    let links = before.boards()[0].outgoing.iter().map(|link| (link.link.target.as_str(), link.resolved_path.is_some())).collect::<Vec<_>>();
    assert_eq!(links, [("Una", true), ("Una.md", true), ("No", false)]);

    let hits = crate::Query::parse("ver", false).search(&before);
    assert_eq!((hits.len(), hits[0].hits.len(), hits[0].count), (1, 1, 0));
    assert_eq!(before.boards()[0].card_at(hits[0].hits[0].start), Some("b"));

    // The cards that show the note were already changed.
    fs::rename(root.join("Una.md"), root.join("Dos.md")).unwrap();
    fs::write(root.join("Lienzo.canvas"), board("Una").replace("\"Una.md\"", "\"Dos.md\"")).unwrap();
    let moved = Moved { paths: vec![(root.join("Una.md"), root.join("Dos.md"))], merged: false };
    let changed = relink(&before, &index(), &moved, crate::LinkPathFormat::Shortest);
    assert_eq!((changed.len(), changed[0].links), (1, 2));
    assert!(changed[0].text.contains("ver [[Dos|x]] ya") && !changed[0].text.contains("Una"));
}

#[test]
fn a_bad_header_says_where_the_wrong_word_is() {
    // The same places that Obsidian 1.15.1 marks.
    for (yaml, wrong) in [
        ("mala: [a, b\notra: x", "otra"),
        ("a: 1\nb: c: d", "c: d"),
        ("a: \"sin cerrar\nb: 1", "---\n\ncuerpo"),
        ("a: 1\n\tb: 2", "\tb"),
        ("a: 1\n b: 2", "1\n b"),
        ("a: {x: 1\nb: 2", "b: 2"),
        ("solo texto", "solo"),
        ("a: 1\na: 2", "a: 2"),
        ("a: 'x' y\nb: 1", "y\n"),
        ("a: ]", "]"),
    ] {
        let note = format!("---\n{yaml}\n---\n\ncuerpo\n");
        let (end, at) = bad_frontmatter(&note).unwrap();
        assert!(note[at..].starts_with(wrong), "{yaml:?}: {:?}", &note[at..]);
        assert!(note[end..].starts_with("\ncuerpo"));
    }
    assert!(bad_frontmatter("---\na: 1\n---\ncuerpo").is_none() && bad_frontmatter("cuerpo").is_none());
}
