use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use core_model::{
    Project, RecentProject, load_recent, remove_project_folder, remove_recent, save_recent, upsert_recent,
};

fn item(dir: &Path, zh: &str) -> RecentProject {
    RecentProject {
        root: dir.to_path_buf(),
        family_zh: zh.into(),
        family_en: format!("{zh}-En"),
        last_opened: "2026-12-28T00:00:00Z".into(),
    }
}

#[test]
fn upsert_dedups_by_real_path_and_moves_to_front() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("甲");
    let b = tmp.path().join("乙");
    let c = tmp.path().join("丙");
    for d in [&a, &b, &c] { fs::create_dir_all(d).unwrap(); }

    let mut list = Vec::new();
    upsert_recent(&mut list, item(&a, "甲"));
    upsert_recent(&mut list, item(&b, "乙"));
    upsert_recent(&mut list, item(&a, "甲改"));
    upsert_recent(&mut list, item(&c, "丙"));

    assert_eq!(list.len(), 3, "重复添加同一文件夹不得产生重复条目");
    assert_eq!(list[0].family_zh, "丙");
    assert_eq!(list[1].family_zh, "甲改", "重新打开应移到最前并刷新名称");
}

#[test]
fn remove_recent_only_drops_matching_records() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    let mut list = vec![item(&a, "A"), item(&b, "B")];
    let mut keys = BTreeSet::new();
    keys.insert(a.clone());
    remove_recent(&mut list, &keys);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].root, b);
}

#[test]
fn load_save_roundtrip_and_bak_fallback_and_both_corrupt_err() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join("sub").join("recent.json");
    assert_eq!(load_recent(&store).unwrap(), Vec::new(), "首次没有文件应返回空列表");

    save_recent(&store, &[item(Path::new("/tmp/p1"), "第一版")]).unwrap();
    let v2 = vec![item(Path::new("/tmp/p2"), "第二版"), item(Path::new("/tmp/p1"), "旧项目")];
    save_recent(&store, &v2).unwrap();
    assert_eq!(load_recent(&store).unwrap(), v2);
    // 第二次 save 已把第一版写入 .bak；主文件损坏后应回退读第一版
    fs::write(&store, b"{ broken json").unwrap();
    let recovered = load_recent(&store).unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].family_zh, "第一版");

    let bak = store.with_file_name("recent.json.bak");
    fs::write(&bak, b"also broken").unwrap();
    assert!(load_recent(&store).is_err(), "主备皆坏必须报错，不能静默返回空表导致后续覆盖");
}

#[test]
fn remove_project_folder_guards_and_deletion() {
    let tmp = tempfile::tempdir().unwrap();
    let proj_dir = tmp.path().join("真项目");
    let proj = Project::create(&proj_dir, "测试", "Test", "Test").unwrap();
    assert!(proj.root.join("project.json").exists());

    let real_home = tmp.path().to_path_buf();
    // 删除真项目：成功
    remove_project_folder(&proj_dir, &[&real_home]).unwrap();
    assert!(!proj_dir.exists(), "确认删除后项目文件夹应被删除");
    // 已不存在的目录幂等返回 Ok
    remove_project_folder(&proj_dir, &[&real_home]).unwrap();

    // 普通文件夹（无 project.json）拒绝删除
    let plain = tmp.path().join("普通资料夹");
    fs::create_dir_all(&plain).unwrap();
    fs::write(plain.join("重要.txt"), b"keep me").unwrap();
    assert!(remove_project_folder(&plain, &[&real_home]).is_err());
    assert!(plain.join("重要.txt").exists(), "非项目目录绝不能被删");

    // 保护目录本身、以及包含保护目录的祖先拒绝删除；保护目录里的项目子目录正常可删
    let nested = tmp.path().join("外层").join("内项目");
    Project::create(&nested, "嵌套", "Nested", "Nested").unwrap();
    let outer = tmp.path().join("外层");
    assert!(remove_project_folder(&nested, &[&outer]).is_ok(), "保护目录里的项目子目录应正常允许删除");
    assert!(!nested.exists());

    Project::create(&nested, "嵌套2", "Nested2", "Nested2").unwrap();
    assert!(remove_project_folder(&outer, &[&outer]).is_err(), "保护目录本身拒绝删除");
    assert!(remove_project_folder(&outer, &[&nested]).is_err(), "包含保护子目录的上级项目目录也拒绝删除");
    assert!(nested.exists(), "被拦截时内部项目文件必须完好");

    // 名字前缀相似的兄弟目录不应被误判为祖先（如 `pa` 与 `parent`）
    let pa = tmp.path().join("pa");
    let parent_proj = tmp.path().join("parent");
    fs::create_dir_all(&pa).unwrap();
    Project::create(&parent_proj, "前缀兄弟", "Sibling", "Sibling").unwrap();
    remove_project_folder(&parent_proj, &[&pa]).unwrap();
    assert!(!parent_proj.exists(), "字符串前缀相同但非路径祖先的保护项不应误拦截");
}
