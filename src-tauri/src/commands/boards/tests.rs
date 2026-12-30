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

fn as_restore(i: &BoardItem) -> BoardItemRestore {
    BoardItemRestore {
        id: i.id.clone(),
        kind: i.kind.clone(),
        x: i.x,
        y: i.y,
        width: i.width,
        height: i.height,
        z: i.z,
        text: i.text.clone(),
        color: i.color.clone(),
        entry_id: i.entry_id.clone(),
        asset_id: i.asset_id.clone(),
        pinned: i.pinned,
    }
}

fn link_restore(l: &BoardLink) -> BoardLinkRestore {
    BoardLinkRestore { id: l.id.clone(), from_item_id: l.from_item_id.clone(), to_item_id: l.to_item_id.clone(), label: l.label.clone(), direction: Some(l.direction.clone()) }
}

#[test]
fn restoring_a_deleted_group_brings_back_the_same_ids_positions_sizes_stacking_and_connectors() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let e = create_entry(&c, &w, "character", "Aria").unwrap();
    let a = asset(&c, &w, "image/png", 100, 50);
    let n = create_item(&c, &b.id, note(5.5, -7.0, "keep\nlines")).unwrap();
    let plain = create_item(&c, &b.id, BoardItemInput { color: Some("".into()), ..note(1.0, 1.0, "plain") }).unwrap();
    let k = create_item(&c, &b.id, card(&e.summary.id)).unwrap();
    let p = create_item(&c, &b.id, picture(&a)).unwrap();
    // A resized, re-coloured, re-stacked, colour-cleared state, so a default would show up as a difference.
    update_item(&c, &n.id, BoardItemUpdate { width: Some(333.0), height: Some(77.0), z: Some(9), color: Some(Some("blue".into())), ..Default::default() }).unwrap();
    update_item(&c, &plain.id, BoardItemUpdate { color: Some(None), ..Default::default() }).unwrap();
    let l1 = create_link(&c, &b.id, &n.id, &k.id, Some("rivals".into())).unwrap();
    let l2 = create_link(&c, &b.id, &p.id, &n.id, None).unwrap();
    let before = get_board(&c, &b.id).unwrap();
    assert_eq!(before.items.iter().find(|i| i.id == plain.id).unwrap().color, None);

    let ids: Vec<String> = [&n, &plain, &k, &p].iter().map(|i| i.id.clone()).collect();
    delete_items(&c, &b.id, &ids).unwrap();
    assert!(get_board(&c, &b.id).unwrap().items.is_empty());

    let items: Vec<BoardItemRestore> = before.items.iter().map(as_restore).collect();
    let links: Vec<BoardLinkRestore> = before.links.iter().map(link_restore).collect();
    let back = restore_items(&c, &b.id, &items, &links).unwrap();
    assert_eq!((back.items.len(), back.links.len()), (4, 2));
    let after = get_board(&c, &b.id).unwrap();
    assert_eq!(after.items, before.items, "same ids, positions, sizes, stacking order, colours and joined details");
    assert_eq!(after.links, before.links);
    assert_eq!(after.items.iter().find(|i| i.id == plain.id).unwrap().color, None, "a cleared colour stays cleared");
    assert_eq!(after.links.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), [l1.id.as_str(), l2.id.as_str()]);
    assert_eq!(list_boards(&c, &w).unwrap()[0].item_count, 4);
}

#[test]
fn restoring_a_single_connector_between_items_that_are_still_there() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    let l = create_link(&c, &b.id, &a.id, &a2.id, Some("x".into())).unwrap();
    delete_link(&c, &l.id).unwrap();
    let r = restore_items(&c, &b.id, &[], &[link_restore(&l)]).unwrap();
    assert_eq!(r.links, vec![l.clone()]);
    assert!(err(restore_items(&c, &b.id, &[], &[link_restore(&l)])).contains("already exists"));
}

#[test]
fn restore_is_validated_like_a_new_item_and_all_or_nothing() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let other = create_board(&c, &w, "Other").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let foreign = create_item(&c, &other.id, note(0.0, 0.0, "f")).unwrap();
    let ok = BoardItemRestore { id: "good-1".into(), ..as_restore(&a) };
    let with = |f: &dyn Fn(&mut BoardItemRestore)| {
        let mut i = BoardItemRestore { id: "bad-1".into(), ..as_restore(&a) };
        f(&mut i);
        i
    };
    // An id that is in use (here and on another board) is refused: a stale undo cannot overwrite anything.
    assert!(err(restore_items(&c, &b.id, &[as_restore(&a)], &[])).contains("already exists"));
    assert!(err(restore_items(&c, &b.id, &[BoardItemRestore { id: foreign.id.clone(), ..as_restore(&a) }], &[])).contains("already exists"));
    for bad_id in ["", "has space", "a/b", "ünï", &"x".repeat(65)] {
        assert!(err(restore_items(&c, &b.id, &[with(&|i| i.id = bad_id.into())], &[])).contains("not valid"), "{bad_id:?}");
    }
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.width = 5.0)], &[])).contains("Width"));
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.height = f64::NAN)], &[])).contains("Height"));
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.x = 1e9)], &[])).contains("between"));
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.z = 5_000_000)], &[])).contains("Stacking"));
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.kind = "weird".into())], &[])).contains("kind"));
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.color = Some("neon".into()))], &[])).contains("Colour"));
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.text = Some("x".repeat(5001)))], &[])).contains("too long"));
    assert!(err(restore_items(&c, &b.id, &[with(&|i| i.entry_id = Some("e".into()))], &[])).contains("Only an entry card"));
    assert!(err(restore_items(&c, "nope", &[], &[])).contains("not found"));

    // An entry or image that is gone (or from another world) cannot come back as a card or picture.
    let e = create_entry(&c, &w, "character", "Aria").unwrap();
    let card_item = create_item(&c, &b.id, card(&e.summary.id)).unwrap();
    let snapshot = as_restore(&card_item);
    delete_item(&c, &card_item.id).unwrap();
    delete_entry(&c, &e.summary.id).unwrap();
    assert!(err(restore_items(&c, &b.id, &[snapshot], &[])).contains("not found"));
    let img = asset(&c, &w, "image/png", 10, 10);
    let pic = create_item(&c, &b.id, picture(&img)).unwrap();
    let snapshot = as_restore(&pic);
    delete_item(&c, &pic.id).unwrap();
    c.execute("DELETE FROM assets WHERE id=?1", [&img]).unwrap();
    assert!(err(restore_items(&c, &b.id, &[snapshot], &[])).contains("not found"));

    // A connector to an item that is not on the board rejects the items restored before it.
    let dangling = BoardLinkRestore { id: "link-1".into(), from_item_id: "good-1".into(), to_item_id: foreign.id.clone(), label: None, direction: None };
    assert!(err(restore_items(&c, &b.id, &[ok.clone()], &[dangling])).contains("on this board"));
    assert_eq!(get_board(&c, &b.id).unwrap().items.len(), 1, "rolled back");
    // A duplicate pair is refused too, in either direction.
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    create_link(&c, &b.id, &a.id, &a2.id, None).unwrap();
    let again = BoardLinkRestore { id: "link-2".into(), from_item_id: a2.id.clone(), to_item_id: a.id.clone(), label: None, direction: None };
    assert!(err(restore_items(&c, &b.id, &[], &[again])).contains("already connected"));
    // The cap on a board still holds for restored items.
    let many: Vec<BoardItemRestore> = (0..1001).map(|i| BoardItemRestore { id: format!("m{i}"), ..ok.clone() }).collect();
    assert!(err(restore_items(&c, &b.id, &many, &[])).contains("At most"));
    // And a good restore of a new id works, with the front stacking kept as given.
    let r = restore_items(&c, &b.id, &[BoardItemRestore { z: -3, ..ok }], &[]).unwrap();
    assert_eq!((r.items[0].id.as_str(), r.items[0].z), ("good-1", -3));
}

#[test]
fn restored_items_count_against_the_item_limit() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "Full").unwrap();
    for i in 0..MAX_ITEMS {
        c.execute(
            "INSERT INTO board_items (id, board_id, kind, x, y, width, height, z, created_at, updated_at) VALUES (?1,?2,'note',0,0,50,50,?3,'t','t')",
            params![format!("i{i}"), b.id, i],
        )
        .unwrap();
    }
    let one = BoardItemRestore { id: "extra".into(), kind: "note".into(), x: 0.0, y: 0.0, width: 50.0, height: 50.0, z: 0, text: None, color: None, entry_id: None, asset_id: None, pinned: false };
    assert!(err(restore_items(&c, &b.id, &[one], &[])).contains("at most"));
}

#[test]
fn connectors_have_optional_arrowheads_that_are_validated() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    let a3 = create_item(&c, &b.id, note(2.0, 2.0, "c")).unwrap();
    let a4 = create_item(&c, &b.id, note(3.0, 3.0, "d")).unwrap();
    // The default is a plain line, so connectors made the old way look as they did.
    let plain = create_link(&c, &b.id, &a.id, &a2.id, None).unwrap();
    assert_eq!(plain.direction, "none");
    let fwd = create_link_with_direction(&c, &b.id, &a.id, &a3.id, None, Some("forward".into())).unwrap();
    assert_eq!(fwd.direction, "forward");
    let both = create_link_with_direction(&c, &b.id, &a.id, &a4.id, None, Some("  BOTH ".into())).unwrap();
    assert_eq!(both.direction, "both", "trimmed and case-insensitive");
    let blank = create_link_with_direction(&c, &b.id, &a2.id, &a3.id, None, Some("".into())).unwrap();
    assert_eq!(blank.direction, "none");
    let omitted = create_link_with_direction(&c, &b.id, &a2.id, &a4.id, None, None).unwrap();
    assert_eq!(omitted.direction, "none");
    assert!(err(create_link_with_direction(&c, &b.id, &a3.id, &a4.id, None, Some("sideways".into()))).contains("Arrowheads must be one of"));
    assert_eq!(get_board(&c, &b.id).unwrap().links.len(), 5, "the refused one was not created");

    for d in ["back", "both", "forward", "none"] {
        assert_eq!(set_link_direction(&c, &plain.id, d).unwrap().direction, d);
    }
    assert_eq!(set_link_direction(&c, &plain.id, "Back").unwrap().direction, "back");
    assert!(err(set_link_direction(&c, &plain.id, "sideways")).contains("Arrowheads"));
    assert!(err(set_link_direction(&c, &plain.id, "'; DROP TABLE board_links; --")).contains("Arrowheads"));
    assert_eq!(get_link(&c, &plain.id).unwrap().direction, "back", "a refused change leaves it as it was");
    assert!(err(set_link_direction(&c, "nope", "none")).contains("not found"));
    // Changing the label keeps the arrowheads, and the arrowheads are part of what the board returns.
    assert_eq!(update_link_label(&c, &plain.id, Some("x".into())).unwrap().direction, "back");
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!(d.links.iter().map(|l| l.direction.as_str()).collect::<Vec<_>>(), ["back", "forward", "both", "none", "none"]);
    // The schema refuses a stray value even if Rust is bypassed.
    assert!(c.execute("UPDATE board_links SET direction='up' WHERE id=?1", [&plain.id]).is_err());
}

#[test]
fn restoring_a_connector_keeps_its_arrowheads() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let a2 = create_item(&c, &b.id, note(1.0, 1.0, "b")).unwrap();
    let l = create_link_with_direction(&c, &b.id, &a.id, &a2.id, Some("x".into()), Some("back".into())).unwrap();
    let before = get_board(&c, &b.id).unwrap();
    delete_items(&c, &b.id, &[a.id.clone()]).unwrap();
    let items: Vec<BoardItemRestore> = before.items.iter().filter(|i| i.id == a.id).map(as_restore).collect();
    let back = restore_items(&c, &b.id, &items, &[link_restore(&l)]).unwrap();
    assert_eq!(back.links[0].direction, "back");
    assert_eq!(get_board(&c, &b.id).unwrap().links, before.links);
    // A restore without a direction (an older caller) is a plain line; a bad one is refused and rolls everything back.
    delete_link(&c, &l.id).unwrap();
    let json: BoardLinkRestore = serde_json::from_str(&format!(r#"{{"id":"{}","from_item_id":"{}","to_item_id":"{}","label":null}}"#, l.id, a.id, a2.id)).unwrap();
    assert_eq!(restore_items(&c, &b.id, &[], &[json]).unwrap().links[0].direction, "none");
    delete_link(&c, &l.id).unwrap();
    let bad = BoardLinkRestore { direction: Some("diagonal".into()), ..link_restore(&l) };
    assert!(err(restore_items(&c, &b.id, &[], &[bad])).contains("Arrowheads"));
    assert!(get_board(&c, &b.id).unwrap().links.is_empty());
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

#[test]
fn items_start_unpinned_and_pin_round_trips() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let n = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    assert!(!n.pinned);
    let p = update_item(&c, &n.id, BoardItemUpdate { pinned: Some(true), ..Default::default() }).unwrap();
    assert!(p.pinned);
    assert!(get_board(&c, &b.id).unwrap().items[0].pinned);
    let u = update_item(&c, &n.id, BoardItemUpdate { pinned: Some(false), ..Default::default() }).unwrap();
    assert!(!u.pinned);
}

#[test]
fn restore_keeps_pinned() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let n = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let mut r = as_restore(&n);
    r.id = "restored-1".into();
    r.pinned = true;
    let done = restore_items(&c, &b.id, &[r], &[]).unwrap();
    assert!(done.items[0].pinned);
}

#[test]
fn existing_rows_migrate_as_unpinned() {
    let c = Connection::open_in_memory().unwrap();
    crate::db::configure(&c).unwrap();
    crate::db::migrate_to(&c, 17).unwrap();
    let b = ensure_default_book(&c).unwrap();
    c.execute("INSERT INTO boards (id, world_id, name, created_at, updated_at) VALUES ('bd', ?1, 'B', 't', 't')", [&b.world_id]).unwrap();
    c.execute(
        "INSERT INTO board_items (id, board_id, kind, x, y, width, height, z, text, created_at, updated_at) VALUES ('it','bd','note',0,0,10,10,0,'x','t','t')",
        [],
    )
    .unwrap();
    crate::db::migrate_to(&c, 18).unwrap();
    let pinned: i64 = c.query_row("SELECT pinned FROM board_items WHERE id='it'", [], |r| r.get(0)).unwrap();
    assert_eq!(pinned, 0);
}

fn pin(c: &Connection, id: &str, on: bool) {
    update_item(c, id, BoardItemUpdate { pinned: Some(on), ..Default::default() }).unwrap();
}

#[test]
fn pinned_item_rejects_single_geometry_edit_and_delete() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let n = create_item(&c, &b.id, note(5.0, 5.0, "a")).unwrap();
    pin(&c, &n.id, true);
    for u in [
        BoardItemUpdate { x: Some(9.0), ..Default::default() },
        BoardItemUpdate { y: Some(9.0), ..Default::default() },
        BoardItemUpdate { width: Some(90.0), ..Default::default() },
        BoardItemUpdate { height: Some(90.0), ..Default::default() },
    ] {
        assert!(err(update_item(&c, &n.id, u)).contains("pinned"));
    }
    let ok = update_item(&c, &n.id, BoardItemUpdate { text: Some(Some("t".into())), color: Some(Some("blue".into())), z: Some(7), ..Default::default() }).unwrap();
    assert_eq!((ok.text.as_deref(), ok.z, ok.x), (Some("t"), 7, 5.0));
    assert!(err(delete_item(&c, &n.id)).contains("pinned"));
    assert_eq!(get_board(&c, &b.id).unwrap().items.len(), 1);
    let moved = update_item(&c, &n.id, BoardItemUpdate { pinned: Some(false), x: Some(9.0), ..Default::default() }).unwrap();
    assert_eq!((moved.pinned, moved.x), (false, 9.0));
    delete_item(&c, &n.id).unwrap();
}

#[test]
fn bulk_move_skips_pinned_and_reports_them() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let p = create_item(&c, &b.id, note(1.0, 1.0, "p")).unwrap();
    let d = create_item(&c, &b.id, note(2.0, 2.0, "d")).unwrap();
    pin(&c, &p.id, true);
    let skipped = move_items(&c, &b.id, &[mv(&a.id, 10.0, 10.0), mv(&p.id, 20.0, 20.0), mv(&d.id, 30.0, 30.0)]).unwrap();
    assert_eq!(skipped, vec![p.id.clone()]);
    let items = get_board(&c, &b.id).unwrap().items;
    let at = |id: &str| items.iter().find(|i| i.id == id).map(|i| (i.x, i.y)).unwrap();
    assert_eq!((at(&a.id), at(&p.id), at(&d.id)), ((10.0, 10.0), (1.0, 1.0), (30.0, 30.0)));
    let before = get_board(&c, &b.id).unwrap().board.updated_at;
    let all = move_items(&c, &b.id, &[mv(&p.id, 99.0, 99.0)]).unwrap();
    assert_eq!(all, vec![p.id.clone()]);
    assert_eq!(get_board(&c, &b.id).unwrap().board.updated_at, before, "nothing written, board not touched");
}

#[test]
fn bulk_delete_skips_pinned_and_reports_them() {
    let (c, w) = setup();
    let b = create_board(&c, &w, "B").unwrap();
    let a = create_item(&c, &b.id, note(0.0, 0.0, "a")).unwrap();
    let p = create_item(&c, &b.id, note(1.0, 1.0, "p")).unwrap();
    create_link(&c, &b.id, &a.id, &p.id, None).unwrap();
    pin(&c, &p.id, true);
    let skipped = delete_items(&c, &b.id, &[a.id.clone(), p.id.clone()]).unwrap();
    assert_eq!(skipped, vec![p.id.clone()]);
    let d = get_board(&c, &b.id).unwrap();
    assert_eq!(d.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(), vec![p.id.clone()]);
    assert!(d.links.is_empty(), "the deleted item's connector goes with it");
    let foreign = create_board(&c, &w, "O").unwrap();
    let other = create_item(&c, &foreign.id, note(0.0, 0.0, "x")).unwrap();
    assert!(err(delete_items(&c, &b.id, &[p.id.clone(), other.id])).contains("on this board"));
    assert_eq!(get_board(&c, &b.id).unwrap().items.len(), 1);
}

/// Four notes a, b, c, d (z 0..3) and their ids.
fn four(c: &Connection) -> (String, Vec<String>) {
    let w = ensure_default_book(c).unwrap().world_id;
    let b = create_board(c, &w, "B").unwrap();
    let ids = ["a", "b", "c", "d"].iter().map(|t| create_item(c, &b.id, note(0.0, 0.0, t)).unwrap().id).collect();
    (b.id, ids)
}

/// The board's items back to front, as their text.
fn order(c: &Connection, board: &str) -> (String, Vec<i64>) {
    let items = get_board(c, board).unwrap().items;
    (items.iter().map(|i| i.text.clone().unwrap()).collect(), items.iter().map(|i| i.z).collect())
}

fn sel(ids: &[String], which: &[usize]) -> Vec<String> {
    which.iter().map(|i| ids[*i].clone()).collect()
}

#[test]
fn front_and_back_keep_selected_relative_order() {
    let c = open_in_memory().unwrap();
    let (b, ids) = four(&c);
    let changed = reorder_items(&c, &b, &sel(&ids, &[3, 1]), LayerOp::Front).unwrap();
    assert_eq!(order(&c, &b), ("acbd".to_string(), vec![0, 1, 2, 3]));
    assert_eq!(changed.iter().map(|z| (z.id.clone(), z.z)).collect::<Vec<_>>(), vec![(ids[2].clone(), 1), (ids[1].clone(), 2)]);
    reorder_items(&c, &b, &sel(&ids, &[3, 1]), LayerOp::Back).unwrap();
    assert_eq!(order(&c, &b), ("bdac".to_string(), vec![0, 1, 2, 3]));
}

#[test]
fn forward_and_backward_move_one_step_past_unselected_neighbour() {
    let c = open_in_memory().unwrap();
    let (b, ids) = four(&c);
    reorder_items(&c, &b, &sel(&ids, &[1]), LayerOp::Forward).unwrap();
    assert_eq!(order(&c, &b).0, "acbd");
    reorder_items(&c, &b, &sel(&ids, &[1]), LayerOp::Backward).unwrap();
    assert_eq!(order(&c, &b).0, "abcd");
    reorder_items(&c, &b, &sel(&ids, &[1, 2]), LayerOp::Forward).unwrap();
    assert_eq!(order(&c, &b).0, "adbc");
    let c2 = open_in_memory().unwrap();
    let (b2, ids2) = four(&c2);
    assert!(reorder_items(&c2, &b2, &sel(&ids2, &[0]), LayerOp::Backward).unwrap().is_empty(), "already at the back");
    assert!(reorder_items(&c2, &b2, &sel(&ids2, &[3]), LayerOp::Forward).unwrap().is_empty(), "already in front");
    assert!(reorder_items(&c2, &b2, &sel(&ids2, &[2, 3]), LayerOp::Front).unwrap().is_empty(), "already the top two");
}

#[test]
fn reorder_renormalises_duplicate_and_sparse_z() {
    let c = open_in_memory().unwrap();
    let (b, ids) = four(&c);
    for (id, z) in [(&ids[0], 5), (&ids[1], 5), (&ids[2], 900), (&ids[3], 900)] {
        c.execute("UPDATE board_items SET z=?1 WHERE id=?2", params![z, id]).unwrap();
    }
    reorder_items(&c, &b, &sel(&ids, &[0]), LayerOp::Front).unwrap();
    assert_eq!(order(&c, &b), ("bcda".to_string(), vec![0, 1, 2, 3]));
}

#[test]
fn reorder_works_on_pinned_items_and_rejects_bad_requests() {
    let c = open_in_memory().unwrap();
    let (b, ids) = four(&c);
    pin(&c, &ids[0], true);
    reorder_items(&c, &b, &sel(&ids, &[0]), LayerOp::Front).unwrap();
    assert_eq!(order(&c, &b).0, "bcda");
    let w = get_board(&c, &b).unwrap().board.world_id;
    let other = create_board(&c, &w, "O").unwrap();
    let foreign = create_item(&c, &other.id, note(0.0, 0.0, "x")).unwrap();
    assert!(err(reorder_items(&c, &b, &[foreign.id], LayerOp::Front)).contains("on this board"));
    assert!(err(reorder_items(&c, &b, &["nope".to_string()], LayerOp::Front)).contains("on this board"));
    assert!(err(reorder_items(&c, &b, &[], LayerOp::Front)).contains("Select at least one item"));
    let many: Vec<String> = (0..1001).map(|i| format!("m{i}")).collect();
    assert!(err(reorder_items(&c, &b, &many, LayerOp::Front)).contains("At most"));
    assert_eq!(order(&c, &b).0, "bcda");
}
