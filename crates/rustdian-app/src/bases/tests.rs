use rustdian_core::{SortOrder, scan_vault_with_inventory};

use super::*;

const NOTES: [(&str, &str); 5] = [
    ("zzB/uno.md", "---\nnum: 3\ntexto: hola Mundo\nsi: true\nlista: [a, b, 3]\nfecha: 2025-03-04\nmomento: 2025-03-04T10:20:30\nvinculo: \"[[dos]]\"\nvacio:\ntags: [x, y/z]\naliases: [Primero]\nobj: {k: 1, j: dos}\ncita: \"12\"\n---\n# T\nver [[dos]] y ![[tres]] #cuerpo"),
    ("zzB/dos.md", "---\nnum: 10\ntexto: Árbol\nfecha: 2024-01-01\n---\ndos"),
    ("zzB/tres.md", "tres"),
    ("zzB/tipos.md", "---\na: \"2025-03-04\"\nb: 2025-03-04 10:20\nd: \"[[dos]] y\"\ne: \"[[dos|ver]]\"\nf: \"[ver](dos.md)\"\ng: \"http://a.b/c\"\nh: \"[x](http://a.b)\"\ni: 12:30\nj: \"#tag\"\nk: 2025\nl: [\"[[dos]]\", 2025-01-01, 2]\nm: yes\nn: ~\no: \"\"\np: [[1,2],[3]]\nq: 1.0\nr: -5\ns: \"2025-03-04T10:20:30Z\"\nt: \"[[no existe]]\"\nu: \"[[dos#Sec|x]]\"\nv: www.a.b\nw: \"  esp \"\nx y: 7\nMayus: 1\ntags: suelto\ncssclasses: c1, c2\naliases: uno, dos\nz: a@b.c\n---\nhola"),
    ("zzB/o.base", ""),
];

/// A vault with those notes; the folder goes away with it.
struct Vault(PathBuf, KnowledgeIndex);

impl Vault {
    fn new(name: &str, notes: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("rustdian-bases-{name}-{}", std::process::id()));
        for (path, text) in notes {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let (tree, files) = scan_vault_with_inventory(&root, SortOrder::NameAsc, true, false).unwrap();
        let index = KnowledgeIndex::rebuild_with_inventory(&tree, &files).unwrap();
        Self(root, index)
    }
}

impl Drop for Vault {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn noon() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

#[test]
fn formulas_answer_as_the_original() {
    let vault = Vault::new("answers", &NOTES);
    let base = Base::default();
    let (mut file, mut wrong) = (PathBuf::new(), Vec::new());
    for line in include_str!("answers.txt").lines().skip(1) {
        if let Some(note) = line.strip_prefix('@') {
            file = vault.0.join("zzB").join(note).with_extension("md");
            continue;
        }
        let (formula, wanted) = line.split_once(" => ").unwrap();
        let this = vault.0.join("zzB/o.base");
        let scope = base.scope(&vault.1, &this, &file, noon());
        let found = match parse(formula).map(|formula| scope.eval(&formula)) {
            None => "«null»".to_owned(),
            Some(Ok(value)) => format!("«{}»", value.text()),
            Some(Err(error)) => format!("«Error: {error}»"),
        };
        let wanted = if wanted == "null" { "«null»" } else { &wanted[wanted.find('«').unwrap()..] };
        if found != wanted {
            wrong.push(format!("{formula}: {found}, not {wanted}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn rows_go_in_order_and_in_groups() {
    let notes = [
        ("a10", "v: 10"), ("a2", "v: 2"), ("b", "v: texto"), ("c", "v:"), ("d", "w: 1"), ("e", "v: [z, y]"), ("f", "v: 2025-01-01"), ("g", "v: true"),
        ("h", "v: \"\""), ("i", "v: Árbol"), ("j", "v: arbol2"), ("k", "v: \"[[dos]]\""), ("l", "v: false"), ("m", "v: -3"), ("n", "v: []"),
    ];
    let notes: Vec<(String, String)> = notes.iter().map(|(name, text)| (format!("O/{name}.md"), format!("---\n{text}\n---\n"))).collect();
    let notes: Vec<(&str, &str)> = notes.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    let vault = Vault::new("rows", &notes);
    let run = |view: &str| {
        let base = Base::read(&format!("filters:\n  and:\n    - file.inFolder(\"O\")\nviews:\n  - type: table\n    {view}")).unwrap();
        let groups = base.run(&base.views[0], &vault.1, Path::new("s.base"), noon()).unwrap();
        let names = |group: &Group| group.files.iter().map(|file| file.file_stem().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");
        groups.iter().map(names).collect::<Vec<_>>().join(" | ")
    };
    assert_eq!(run("name: T"), "a2 a10 b c d e f g h i j k l m n");
    assert_eq!(run("sort: [{property: file.name, direction: DESC}]"), "n m l k j i h g f e d c b a10 a2");
    assert_eq!(run("limit: 3"), "a2 a10 b");
    assert_eq!(run("groupBy: {property: v, direction: ASC}"), "h l n | m | k | a2 | a10 | f | i | j | b | g | e | c d");
    assert_eq!(run("filters: {or: [v == 2, {not: ['v']}]}"), "a2 c d h l n");
    let base = Base::read("filters: 'nofn()'").unwrap();
    assert!(base.run(&base.views[0], &vault.1, Path::new("s.base"), noon()).is_err());
    assert!(Base::read("a: [").is_err() && Base::read("- 1").is_err() && Base::read("").is_ok());
}

#[test]
fn a_change_keeps_the_rest_of_the_file() {
    use edit::{Kind, Literal, Node, Rule, note_for, put, remove_formula, set_shown_name, set_sort, turn_sort, view};
    let text = "views:\n  - name: Tabla\n    type: table\n    otra: 1\n    order:\n      - num\n      - formula.doble\nmia: x\nformulas:\n  doble: num * 2\n";
    let base = Base::read(text).unwrap();
    let written = base.changed(|root| {
        let mut sort = Vec::new();
        turn_sort(&mut sort, "note.num");
        turn_sort(&mut sort, "num");
        set_shown_name(root, "num", Some("Número"));
        let view = view(root, 0).unwrap();
        set_sort(view, &sort);
        put(view, "filters", Node::Group("and".into(), vec![Node::Rule("!file.hasTag(\"x\")".into()), Node::Rule(" ".into())]).write());
    });
    let expected = "mia: x\nformulas:\n  doble: num * 2\nproperties:\n  note.num:\n    displayName: Número\nviews:\n  - type: table\n    name: Tabla\n    filters:\n      and:\n        - '!file.hasTag(\"x\")'\n    order:\n      - num\n      - formula.doble\n    sort:\n      - property: num\n        direction: DESC\n    otra: 1\n";
    assert_eq!(written.unwrap(), expected);
    assert_eq!(base.changed(|root| remove_formula(root, "doble")).unwrap(), "mia: x\nviews:\n  - type: table\n    name: Tabla\n    order:\n      - num\n    otra: 1\n");

    // Every filter of the editor is read back as it was written.
    for kind in [Kind::Number, Kind::Text, Kind::List, Kind::Date, Kind::Check, Kind::File, Kind::Other] {
        for (test, _) in kind.tests() {
            let mut rule = Rule { property: "note.x y".into(), test: (*test).into(), values: vec![Literal::Text("a \"b\"".into())] };
            if !rule.takes_values() {
                rule.values.clear();
            }
            assert_eq!(Rule::read(&rule.write()), Some(rule));
        }
    }
    assert!(Rule::read("num + 1 == 3").is_none());
    let filters = [Node::Rule("file.inFolder(\"A/B\")".into()), Node::Group("and".into(), vec![Node::Rule("num == 3".into()), Node::Rule("num > 1".into())])];
    assert_eq!(note_for([&filters[0], &filters[1]]), (Some("A/B".into()), vec![("num".into(), 3.into())]));
}

#[test]
fn a_canvas_is_one_row() {
    let vault = Vault::new("canvas", &[("a.md", ""), ("b.canvas", "{\"nodes\":[],\"edges\":[]}")]);
    let base = Base::read("views:\n  - type: table\n    name: T").unwrap();
    let groups = base.run(&base.views[0], &vault.1, Path::new("s.base"), noon()).unwrap();
    assert_eq!(groups[0].files.len(), 2);
}
