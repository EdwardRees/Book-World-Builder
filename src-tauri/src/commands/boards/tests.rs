use super::*;
use crate::commands::assets::{asset_usage, delete_asset};
use crate::commands::chapters::ensure_default_book;
use crate::commands::entries::{create_entry, delete_entry};
use crate::db::open_in_memory;

fn setup() -> (Connection, String) {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    (c, b.world_id)
}

fn asset(c: &Connection, world: &str, mime: &str, w: i64, h: i64) -> String {
    let id = new_id();
    c.execute(
        "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, width, height, created_at)
         VALUES (?1,?2,?3,'m.png',?4,1,?1,?5,?6,'t')",
        params![id, world, format!("assets/{id}.png"), mime, w, h],
    )
    .unwrap();
    id
}

fn note(x: f64, y: f64, text: &str) -> BoardItemInput {
    BoardItemInput { kind: "note".into(), x, y, width: None, height: None, text: Some(text.into()), color: None, entry_id: None, asset_id: None }
}

fn card(entry: &str) -> BoardItemInput {
    BoardItemInput { kind: "entry".into(), x: 10.0, y: 10.0, width: None, height: None, text: None, color: None, entry_id: Some(entry.into()), asset_id: None }
}

fn picture(asset: &str) -> BoardItemInput {
    BoardItemInput { kind: "image".into(), x: 0.0, y: 0.0, width: None, height: None, text: None, color: None, entry_id: None, asset_id: Some(asset.into()) }
}

fn err<T: std::fmt::Debug>(r: DbResult<T>) -> String {
    r.unwrap_err().to_string()
}

#[test]
fn boards_are_created_renamed_listed_and_deleted() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "  Plot ideas ").unwrap();
    assert_eq!((b.name.as_str(), b.view_zoom, b.view_cx), ("Plot ideas", 1.0, 0.0));
    create_board(&c, &w, "alpha").unwrap();
    assert_eq!(list_boards(&c, &w).unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["alpha", "Plot ideas"]);
    let r = update_board(&c, &b.id, BoardUpdate { name: Some("Moods".into()), ..Default::default() }).unwrap();
    assert_eq!(r.name, "Moods");
    let v = update_board(&c, &b.id, BoardUpdate { view_cx: Some(-250.5), view_cy: Some(40.0), view_zoom: Some(1.5), ..Default::default() }).unwrap();
    assert_eq!((v.view_cx, v.view_cy, v.view_zoom, v.name.as_str()), (-250.5, 40.0, 1.5, "Moods"));
    assert!(err(create_board(&c, &w, "   ")).contains("can't be empty"));
    assert!(err(create_board(&c, &w, &"x".repeat(201))).contains("too long"));
    assert!(err(create_board(&c, "nope", "x")).contains("not found"));
    assert!(err(update_board(&c, &b.id, BoardUpdate { view_zoom: Some(0.0), ..Default::default() })).contains("Zoom"));
    assert!(err(update_board(&c, &b.id, BoardUpdate { view_zoom: Some(f64::NAN), ..Default::default() })).contains("Zoom"));
    assert!(err(update_board(&c, &b.id, BoardUpdate { view_cx: Some(1e12), ..Default::default() })).contains("between"));
    assert!(err(update_board(&c, "nope", BoardUpdate::default())).contains("not found"));
    delete_board(&c, &b.id).unwrap();
    assert_eq!(list_boards(&c, &w).unwrap().len(), 1);
    assert!(err(delete_board(&c, &b.id)).contains("not found"));
}

#[test]
fn items_have_defaults_stack_in_order_and_validate() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let n1 = create_item(&c, &b.id, note(5.0, 6.0, "first")).unwrap();
    let n2 = create_item(&c, &b.id, note(0.0, 0.0, "second\nline two")).unwrap();
    assert_eq!((n1.kind.as_str(), n1.color.as_deref(), n1.width, n1.height, n1.z), ("note", Some("yellow"), 200.0, 160.0, 0));
    assert_eq!(n2.z, 1);
    assert_eq!(n2.text.as_deref(), Some("second\nline two"));
    let blank = create_item(&c, &b.id, note(0.0, 0.0, "   ")).unwrap();
    assert_eq!(blank.text, None, "a blank note is allowed and stores no text");

    let mut inp = note(0.0, 0.0, "x");
    inp.color = Some(" Pink ".into());
    assert_eq!(create_item(&c, &b.id, inp).unwrap().color.as_deref(), Some("pink"));
    let mut inp = note(0.0, 0.0, "x");
    inp.color = Some("url(javascript:alert(1))".into());
    assert!(err(create_item(&c, &b.id, inp)).contains("Colour"));
    let mut inp = note(0.0, 0.0, "x");
    inp.color = Some("#ff0000".into());
    assert!(err(create_item(&c, &b.id, inp)).contains("Colour"), "only named colours");

    let bad = |f: fn(&mut BoardItemInput)| {
        let mut i = note(1.0, 1.0, "x");
        f(&mut i);
        err(create_item(&c, &b.id, i))
    };
    assert!(bad(|i| i.x = f64::INFINITY).contains("between"));
    assert!(bad(|i| i.y = 100_001.0).contains("between"));
    assert!(bad(|i| i.width = Some(5.0)).contains("Width"));
    assert!(bad(|i| i.height = Some(5000.0)).contains("Height"));
    assert!(bad(|i| i.text = Some("a".repeat(5001))).contains("too long"));
    assert!(bad(|i| i.text = Some("bell\u{7}".into())).contains("control"));
    assert!(bad(|i| i.kind = "frame".into()).contains("kind"));
    assert!(bad(|i| i.entry_id = Some("e".into())).contains("Only an entry card"));
    assert!(bad(|i| i.asset_id = Some("a".into())).contains("Only an image"));
    assert!(err(create_item(&c, "nope", note(0.0, 0.0, "x"))).contains("not found"));

    let u = update_item(&c, &n1.id, BoardItemUpdate { x: Some(-20.0), width: Some(300.0), z: Some(9), text: Some(None), color: Some(Some("blue".into())), ..Default::default() }).unwrap();
    assert_eq!((u.x, u.y, u.width, u.height, u.z, u.text, u.color.as_deref()), (-20.0, 6.0, 300.0, 160.0, 9, None, Some("blue")));
    assert!(err(update_item(&c, &n1.id, BoardItemUpdate { width: Some(39.9), ..Default::default() })).contains("Width"));
    assert!(err(update_item(&c, &n1.id, BoardItemUpdate { color: Some(Some("nope".into())), ..Default::default() })).contains("Colour"));
    assert!(err(update_item(&c, "nope", BoardItemUpdate::default())).contains("not found"));
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!(d.items.last().unwrap().id, n1.id, "z orders the items back to front");
}

#[test]
fn entry_cards_show_the_entry_and_reject_foreign_or_duplicate_entries() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let e = create_entry(&c, &w, "character", "Aria").unwrap();
    crate::commands::entries::update_entry(&c, &e.summary.id, crate::commands::entries::EntryUpdate { summary: Some(Some("A queen".into())), ..Default::default() }).unwrap();
    let it = create_item(&c, &b.id, card(&e.summary.id)).unwrap();
    assert_eq!((it.entry_name.as_deref(), it.entry_type.as_deref(), it.entry_slug.as_deref(), it.entry_summary.as_deref()), (Some("Aria"), Some("character"), Some("aria"), Some("A queen")));
    assert_eq!(it.color, None);
    assert!(err(create_item(&c, &b.id, card(&e.summary.id))).contains("already on this board"));
    assert!(err(create_item(&c, &b.id, card("nope"))).contains("not found"));
    let mut no_entry = card("x");
    no_entry.entry_id = None;
    assert!(err(create_item(&c, &b.id, no_entry)).contains("needs an entry"));
    // A different world's entry is refused.
    c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    let other = create_entry(&c, "w2", "place", "Elsewhere").unwrap();
    assert!(err(create_item(&c, &b.id, card(&other.summary.id))).contains("different world"));
    // The same entry may sit on another board.
    let b2 = create_board(&c, &w, "B2").unwrap();
    create_item(&c, &b2.id, card(&e.summary.id)).unwrap();
    let refs = boards_for_entry(&c, &e.summary.id).unwrap();
    assert_eq!(refs.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["B", "B2"]);
    // The entry's later edits show up in the board.
    crate::commands::entries::update_entry(&c, &e.summary.id, crate::commands::entries::EntryUpdate { name: Some("Queen Aria".into()), ..Default::default() }).unwrap();
    assert_eq!(get_board(&c, &b.id).unwrap().items[0].entry_name.as_deref(), Some("Queen Aria"));
}

#[test]
fn images_come_only_from_the_asset_store_and_keep_their_proportions() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = asset(&c, &w, "image/png", 400, 200);
    let it = create_item(&c, &b.id, picture(&a)).unwrap();
    assert_eq!((it.width, it.height, it.asset_id.as_deref(), it.asset_width), (240.0, 120.0, Some(a.as_str()), Some(400)));
    let tall = asset(&c, &w, "image/png", 10, 1000);
    let it = create_item(&c, &b.id, picture(&tall)).unwrap();
    assert!(it.height <= MAX_SIZE && it.width >= MIN_SIZE);
    let unknown_size = asset(&c, &w, "image/png", 0, 0);
    assert_eq!(create_item(&c, &b.id, picture(&unknown_size)).unwrap().height, 180.0);
    assert!(err(create_item(&c, &b.id, picture("../../etc/passwd"))).contains("not found"), "a path is not an asset id");
    let txt = asset(&c, &w, "text/plain", 1, 1);
    assert!(err(create_item(&c, &b.id, picture(&txt))).contains("image file"));
    c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    let foreign = asset(&c, "w2", "image/png", 5, 5);
    assert!(err(create_item(&c, &b.id, picture(&foreign))).contains("different world"));
    let mut none = picture("x");
    none.asset_id = None;
    assert!(err(create_item(&c, &b.id, none)).contains("needs an image"));
}

#[test]
fn batch_moves_are_atomic_and_scoped_to_the_board() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let other = create_board(&c, &w, "Other").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    let foreign = create_item(&c, &other.id, note(7.0, 7.0, "c")).unwrap();
    move_items(&c, &b.id, &[mv(&a.id, 50.0, -5.5), mv(&a2.id, 9.0, 9.0)]).unwrap();
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!((d.items[0].x, d.items[0].y, d.items[1].x), (50.0, -5.5, 9.0));
    assert_eq!((d.items[0].width, d.items[0].height), (200.0, 160.0), "a plain move keeps the size");
    // A bad member rejects everything, including the good moves before it.
    let r = move_items(&c, &b.id, &[mv(&a.id, 1.0, 1.0), mv(&foreign.id, 0.0, 0.0)]);
    assert!(err(r).contains("not found"));
    assert_eq!(get_board(&c, &b.id).unwrap().items[0].x, 50.0, "rolled back");
    assert_eq!(get_board(&c, &other.id).unwrap().items[0].x, 7.0);
    assert!(err(move_items(&c, &b.id, &[mv(&a.id, f64::NAN, 0.0)])).contains("between"));
    assert!(err(move_items(&c, &b.id, &[mv(&a.id, 2e5, 0.0)])).contains("between"));
    let many: Vec<ItemMove> = (0..1001).map(|_| mv(&a.id, 0.0, 0.0)).collect();
    assert!(err(move_items(&c, &b.id, &many)).contains("At most"));
    move_items(&c, &b.id, &[]).unwrap();
    assert!(err(move_items(&c, "nope", &[])).contains("not found"));
}

fn mv(id: &str, x: f64, y: f64) -> ItemMove {
    ItemMove { id: id.into(), x, y, width: None, height: None }
}

#[test]
fn batch_moves_can_resize_and_validate_the_size() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    let sized = ItemMove { id: a.id.clone(), x: -20.0, y: -10.0, width: Some(300.0), height: Some(90.0) };
    let width_only = ItemMove { id: a2.id.clone(), x: 1.0, y: 1.0, width: Some(55.0), height: None };
    move_items(&c, &b.id, &[sized, width_only]).unwrap();
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!((d.items[0].x, d.items[0].y, d.items[0].width, d.items[0].height), (-20.0, -10.0, 300.0, 90.0));
    assert_eq!((d.items[1].width, d.items[1].height), (55.0, 160.0), "an omitted size is unchanged");
    for bad in [Some(39.0), Some(2001.0), Some(f64::NAN), Some(f64::INFINITY)] {
        let m = ItemMove { id: a.id.clone(), x: 0.0, y: 0.0, width: bad, height: None };
        assert!(err(move_items(&c, &b.id, &[m])).contains("Width"), "{bad:?}");
        let m = ItemMove { id: a.id.clone(), x: 0.0, y: 0.0, width: None, height: bad };
        assert!(err(move_items(&c, &b.id, &[m])).contains("Height"), "{bad:?}");
    }
    // A bad size in the batch rejects the good move before it.
    let ok = ItemMove { id: a2.id.clone(), x: 500.0, y: 500.0, width: None, height: None };
    let bad = ItemMove { id: a.id.clone(), x: 0.0, y: 0.0, width: Some(5.0), height: None };
    assert!(move_items(&c, &b.id, &[ok, bad]).is_err());
    assert_eq!(get_board(&c, &b.id).unwrap().items[1].x, 1.0);
    // The JSON from the UI may leave the sizes out entirely.
    let m: ItemMove = serde_json::from_str(r#"{"id":"x","x":1,"y":2}"#).unwrap();
    assert_eq!((m.width, m.height), (None, None));
}

#[test]
fn connectors_join_two_items_of_a_board_once() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let other = create_board(&c, &w, "Other").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    let foreign = create_item(&c, &other.id, note(7.0, 7.0, "c")).unwrap();
    let l = create_link(&c, &b.id, &a.id, &a2.id, Some(" rivals ".into())).unwrap();
    assert_eq!((l.label.as_deref(), l.from_item_id.as_str()), (Some("rivals"), a.id.as_str()));
    assert!(err(create_link(&c, &b.id, &a.id, &a2.id, None)).contains("already connected"));
    assert!(err(create_link(&c, &b.id, &a2.id, &a.id, None)).contains("already connected"), "either direction");
    assert!(err(create_link(&c, &b.id, &a.id, &a.id, None)).contains("itself"));
    assert!(err(create_link(&c, &b.id, &a.id, &foreign.id, None)).contains("on this board"));
    assert!(err(create_link(&c, &b.id, &a.id, "nope", None)).contains("on this board"));
    let a3 = create_item(&c, &b.id, note(2.0, 2.0, "c")).unwrap();
    assert!(err(create_link(&c, &b.id, &a.id, &a3.id, Some("x".repeat(121)))).contains("too long"));
    let l2 = create_link(&c, &b.id, &a.id, &a3.id, Some("  ".into())).unwrap();
    assert_eq!(l2.label, None);
    assert_eq!(update_link_label(&c, &l2.id, Some("allies".into())).unwrap().label.as_deref(), Some("allies"));
    assert_eq!(update_link_label(&c, &l2.id, None).unwrap().label, None);
    assert_eq!(get_board(&c, &b.id).unwrap().links.len(), 2);
    assert_eq!(list_boards(&c, &w).unwrap().iter().find(|s| s.id == b.id).unwrap().link_count, 2);
    delete_link(&c, &l.id).unwrap();
    assert!(err(delete_link(&c, &l.id)).contains("not found"));
    // Deleting an item takes its connectors with it; the other items stay.
    delete_item(&c, &a.id).unwrap();
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!((d.items.len(), d.links.len()), (2, 0));
    assert!(err(delete_item(&c, &a.id)).contains("not found"));
}

#[test]
fn group_delete_is_atomic_scoped_to_the_board_and_removes_connectors() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let other = create_board(&c, &w, "Other").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    let a3 = create_item(&c, &b.id, note(2.0, 2.0, "c")).unwrap();
    let foreign = create_item(&c, &other.id, note(7.0, 7.0, "x")).unwrap();
    create_link(&c, &b.id, &a.id, &a2.id, None).unwrap();
    create_link(&c, &b.id, &a2.id, &a3.id, None).unwrap();
    // A bad id rejects the whole batch, including the good ids before it.
    assert!(err(delete_items(&c, &b.id, &[a.id.clone(), foreign.id.clone()])).contains("not found"));
    assert!(err(delete_items(&c, &b.id, &[a.id.clone(), "nope".into()])).contains("not found"));
    assert!(err(delete_items(&c, &b.id, &[a.id.clone(), a.id.clone()])).contains("not found"), "twice in one batch");
    assert_eq!(get_board(&c, &b.id).unwrap().items.len(), 3, "rolled back");
    assert_eq!(get_board(&c, &other.id).unwrap().items.len(), 1);
    delete_items(&c, &b.id, &[a.id.clone(), a2.id.clone()]).unwrap();
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!(d.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), [a3.id.as_str()]);
    assert!(d.links.is_empty(), "connectors of deleted items go with them");
    delete_items(&c, &b.id, &[]).unwrap();
    assert!(err(delete_items(&c, "nope", &[])).contains("not found"));
    let many: Vec<String> = (0..1001).map(|i| format!("i{i}")).collect();
    assert!(err(delete_items(&c, &b.id, &many)).contains("At most"));
}

#[test]
fn deleting_an_entry_removes_its_cards_and_connectors_but_not_notes() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let e = create_entry(&c, &w, "character", "Aria").unwrap();
    let n = create_item(&c, &b.id, note(0.0, 0.0, "keep me")).unwrap();
    let k = create_item(&c, &b.id, card(&e.summary.id)).unwrap();
    create_link(&c, &b.id, &n.id, &k.id, None).unwrap();
    delete_entry(&c, &e.summary.id).unwrap();
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!(d.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), [n.id.as_str()]);
    assert!(d.links.is_empty());
    assert_eq!(c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
    assert!(boards_for_entry(&c, &e.summary.id).unwrap().is_empty());
}

#[test]
fn deleting_an_image_removes_its_items_and_usage_reports_boards() {
    let (c, w) = setup();
    let dir = std::env::temp_dir().join(format!("wf-boards-{}", new_id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let b = create_board(&c, &w, "B").unwrap();
    let a = asset(&c, &w, "image/png", 10, 10);
    std::fs::write(dir.join(format!("assets/{a}.png")), b"x").unwrap();
    create_item(&c, &b.id, picture(&a)).unwrap();
    create_item(&c, &b.id, picture(&a)).unwrap();
    assert_eq!(asset_usage(&c, &a).unwrap().boards, 1, "counts boards, not items");
    let report = delete_asset(&c, &dir, &a, false).unwrap();
    assert!(!report.deleted, "refused while a board uses it");
    assert!(delete_asset(&c, &dir, &a, true).unwrap().deleted);
    assert!(get_board(&c, &b.id).unwrap().items.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deleting_a_board_or_world_cascades_and_item_count_is_capped() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(0.0, 0.0, "b")).unwrap();
    create_link(&c, &b.id, &a.id, &a2.id, None).unwrap();
    let n = |t: &str| c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!((n("board_items"), n("board_links")), (2, 1));
    delete_board(&c, &b.id).unwrap();
    assert_eq!((n("boards"), n("board_items"), n("board_links")), (0, 0, 0));
    let b = create_board(&c, &w, "B").unwrap();
    create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    c.execute("DELETE FROM worlds WHERE id=?1", [&w]).unwrap();
    assert_eq!((n("boards"), n("board_items")), (0, 0));

    let (c, w) = setup();
    let b = create_board(&c, &w, "Full").unwrap();
    for i in 0..MAX_ITEMS {
        c.execute(
            "INSERT INTO board_items (id, board_id, kind, x, y, width, height, z, created_at, updated_at) VALUES (?1,?2,'note',0,0,50,50,?3,'t','t')",
            params![format!("i{i}"), b.id, i],
        )
        .unwrap();
    }
    assert!(err(create_item(&c, &b.id, note(0.0, 0.0, "one more"))).contains("at most"));
}

#[test]
fn schema_rejects_inconsistent_items_even_if_rust_is_bypassed() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let ins = |kind: &str, entry: Option<&str>| {
        c.execute(
            "INSERT INTO board_items (id, board_id, kind, x, y, width, height, entry_id, created_at, updated_at) VALUES (?1,?2,?3,0,0,50,50,?4,'t','t')",
            params![new_id(), b.id, kind, entry],
        )
    };
    assert!(ins("entry", None).is_err());
    assert!(ins("note", Some("x")).is_err());
    assert!(ins("bogus", None).is_err());
}
