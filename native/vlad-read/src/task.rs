//! Görev kayıtları — SÖZLEŞME (T20261128-20). TS kaynakları:
//! - `list_tasks`: `src/tasks/store.ts` listTasksWithWarnings — `listMdFiles(tasks)` sırası, her dosya parseDoc +
//!   validate("task"); filtre okuma+doğrulamadan SONRA (`state` içerme, `project ===`, `parent ===`).
//!   Rust: herhangi bir dosyada okuma/ayrıştırma/şema hatası → `Defer` (TS o dosyayı `warnings`'e yazar; ileti metnini
//!   TS üretir). Dolayısıyla ikilinin ürettiği çıktıda `warnings` her zaman `[]`'dir. Filtre dışı kalan dosya da
//!   doğrulanır (TS gibi: hatalı dosya filtreden bağımsız uyarı üretir).
//! - `model_info`: `modelInfo` — `role` doluysa `<home>/roles/<role>.md` frontmatter `model`; rol okunamazsa/yoksa
//!   role_model null; `effective_model = task.model ?? role_model ?? null`. TS `getRole` doğrulaması (rol şeması)
//!   Rust'ta birebir değilse `Defer::Role`. Aynı çağrıda rol dosyası bir kez okunur (önbellek).
//! - `integration_worktrees`: `src/tasks/launch.ts` integrationWorktrees + kit `integrationInfo` — yalnız
//!   `kind: pipeline`; çatının ve fazlarının projeleri (ilk görülme sırası), kartı olmayan proje atlanır, `projectPath`
//!   ve `worktreePath(cfg, repo, id, platform)`; aynı worktree bir kez. Hata → alan YOK (kit `catch { return {} }`).
//!   Rust: `projectPath`/`worktreePath` kurallarından emin olunamazsa `Defer::Config`.

use crate::defer::Defer;
use crate::json::{Obj, Value};
use crate::paths::{ConfigView, KbPaths};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Frontmatter, YAML anahtar sırasıyla (JS `{...t.data}` sırası).
    pub data: Obj,
    /// `## İlerleme` bölümünün son boş olmayan satırı (task idle `last_log`). Gövdenin kendisi saklanmaz: gerçek kb'de
    /// ~20 MB gövde bellekte kalıyordu (S14 RSS ≤20 MB).
    pub last_log: Option<String>,
    pub file: PathBuf,
}

impl Task {
    pub fn str_field(&self, k: &str) -> Option<&str> {
        match self.data.get(k) {
            Some(Value::Str(s)) => Some(s),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskFilter {
    pub state: Option<Vec<String>>,
    pub project: Option<String>,
    pub parent: Option<String>,
}

/// Rol dosyası önbelleği (tek çağrı ömrü).
#[derive(Debug, Default)]
pub struct RoleCache {
    pub models: Vec<(String, Option<String>)>,
}

/// `parseDoc` eşi: (frontmatter nesnesi, gövde). Frontmatter yoksa TS fırlatır → `Defer::Yaml`.
pub fn read_doc(file: &Path) -> Result<(Obj, String), Defer> {
    let text = crate::kb::read_text(file)?;
    let (front, body) = crate::kb::split_doc(&text)
        .map_err(|_| Defer::Yaml(format!("frontmatter yok: {}", file.display())))?;
    Ok((crate::frontmatter::parse(&front)?, body))
}

/// Tüm görevler (dosya adı sırası), her biri doğrulanmış. Bir dosya bile okunamaz/geçersizse defer (TS uyarı yazar).
pub fn load_all(kb: &KbPaths) -> Result<Vec<Task>, Defer> {
    let files = crate::kb::list_md_files(&kb.tasks)?;
    if !files.is_empty() {
        crate::schema::check_pin(&kb.schemas, "task")?;
    }
    // dosyalar ardışık parçalara bölünüp paralel okunur (gerçek kb ~1800 dosya/20 MB; S14 ≤40 ms); sonuçlar dosya
    // sırasıyla birleşir, ilk hatalı dosya (sırayla) defer nedeni olur — tek iş parçacıklı sürümle aynı sonuç
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(4);
    let chunk = files.len().div_ceil(threads).max(64);
    let parts: Vec<Vec<Result<Task, Defer>>> = std::thread::scope(|s| {
        let handles: Vec<_> = files
            .chunks(chunk)
            .map(|c| s.spawn(move || c.iter().map(|f| load_one(f.clone())).collect()))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
            .collect()
    });
    parts.into_iter().flatten().collect()
}

fn load_one(file: PathBuf) -> Result<Task, Defer> {
    let (data, body) = read_doc(&file)?;
    crate::schema::validate_task(&data).map_err(|e| match e {
        Defer::Time(d) => Defer::Time(format!("{}: {d}", file.display())),
        e => Defer::Schema(format!("{}: {}", file.display(), e.detail())),
    })?;
    let last_log = crate::kb::get_section(&body, "## İlerleme")
        .unwrap_or_default()
        .split('\n')
        .rfind(|l| !l.is_empty())
        .map(str::to_string);
    Ok(Task {
        data,
        last_log,
        file,
    })
}

impl TaskFilter {
    pub fn matches(&self, t: &Task) -> bool {
        let state = t.str_field("state").unwrap_or_default();
        self.state
            .as_ref()
            .is_none_or(|s| s.iter().any(|x| x == state))
            && self
                .project
                .as_ref()
                .is_none_or(|p| t.str_field("project") == Some(p.as_str()))
            && self
                .parent
                .as_ref()
                .is_none_or(|p| t.str_field("parent") == Some(p.as_str()))
    }
}

/// Filtreye uyan görevler (dosya adı sırası). Tüm kb doğrulanır; bir dosya bile hatalıysa defer.
pub fn list_tasks(kb: &KbPaths, f: &TaskFilter) -> Result<Vec<Task>, Defer> {
    Ok(load_all(kb)?.into_iter().filter(|t| f.matches(t)).collect())
}

pub const ADVISOR_ALIASES: [&str; 3] = ["finans", "pazarlama", "growth"];

/// `getRole(slug).model ?? null`; TS'in fırlatıp `modelInfo`'nun yuttuğu her durum `Ok(None)`.
fn role_model(kb: &KbPaths, slug: &str) -> Result<Option<String>, Defer> {
    let file = kb.roles.join(format!("{slug}.md"));
    let advisor = kb.roles.join("advisor.md");
    let (file, want_slug) = if ADVISOR_ALIASES.contains(&slug)
        && !crate::kb::exists(&file)
        && crate::kb::exists(&advisor)
    {
        (advisor, "advisor")
    } else if !crate::schema::slug_lower(slug) || !crate::kb::exists(&file) {
        return Ok(None);
    } else {
        (file, slug)
    };
    // readRole: symlink → fırlatır (null); okuma hatası (dizin vb.) → fırlatır, ama geçici G/Ç hatasından emin olmak için defer
    let meta = std::fs::symlink_metadata(&file)
        .map_err(|e| Defer::Role(format!("{}: {e}", file.display())))?;
    if meta.file_type().is_symlink() {
        return Ok(None);
    }
    let text = match crate::kb::read_text(&file) {
        Ok(t) => t,
        Err(e) => return Err(Defer::Role(format!("{}: {}", file.display(), e.detail()))),
    };
    let Ok((front, _)) = crate::kb::split_doc(&text) else {
        return Ok(None);
    }; // "frontmatter yok"
    let data = crate::frontmatter::parse(&front)?;
    crate::schema::check_pin(&kb.schemas, "role")?;
    if crate::schema::validate_role(&data).is_err() || data.str("slug") != Some(want_slug) {
        return Ok(None);
    }
    Ok(data.str("model").map(str::to_string))
}

/// (role_model, effective_model) — ikisi de `Value::Str` ya da `Value::Null`.
pub fn model_info(kb: &KbPaths, cache: &mut RoleCache, t: &Task) -> Result<(Value, Value), Defer> {
    let role = match t.str_field("role").filter(|r| !r.is_empty()) {
        None => None,
        Some(slug) => match cache.models.iter().find(|(s, _)| s == slug) {
            Some((_, m)) => m.clone(),
            None => {
                let m = role_model(kb, slug)?;
                cache.models.push((slug.to_string(), m.clone()));
                m
            }
        },
    };
    let role_v = role.clone().map_or(Value::Null, Value::Str);
    let effective = match t.data.get("model") {
        Some(Value::Str(m)) => Value::Str(m.clone()),
        _ => role_v.clone(),
    };
    Ok((role_v, effective))
}

/// node `path.posix.normalize`
fn posix_normalize(p: &str) -> String {
    if p.is_empty() {
        return ".".into();
    }
    let abs = p.starts_with('/');
    let trailing = p.ends_with('/');
    let mut st: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if st.last().is_some_and(|l| *l != "..") {
                    st.pop();
                } else if !abs {
                    st.push("..");
                }
            }
            s => st.push(s),
        }
    }
    let mut out = st.join("/");
    if out.is_empty() && !abs {
        out.push('.');
    }
    if trailing && !out.is_empty() && out != "." {
        out.push('/');
    } else if trailing && out == "." {
        out = "./".into();
    }
    if abs {
        out.insert(0, '/');
    }
    out
}

/// node `path.posix.join(a, b)`
fn posix_join(a: &str, b: &str) -> String {
    let parts: Vec<&str> = [a, b].into_iter().filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return ".".into();
    }
    posix_normalize(&parts.join("/"))
}

/// `repoNameOf`: sondaki ayırıcılar atılır, son `[\\/]` parçası.
fn repo_name_of(p: &str) -> &str {
    let t = p.trim_end_matches(['\\', '/']);
    t.rsplit(['\\', '/']).next().unwrap_or("")
}

/// `projectPath(slug, cfg)` — kart okunamazsa (TS fırlatır → alan yok) emin olmak için defer.
pub fn project_path(kb: &KbPaths, cfg: &ConfigView, slug: &str) -> Result<String, Defer> {
    let file = kb.projects.join(format!("{slug}.md"));
    let (data, _) = read_doc(&file)?;
    let Some(path) = data.str("path") else {
        return Err(Defer::Config(format!("{slug}: kart path dizgi değil")));
    };
    if crate::kb::exists(Path::new(path)) || cfg.brain().is_none() {
        return Ok(path.to_string());
    }
    let name = repo_name_of(path);
    let roots = cfg
        .brain_roots()
        .ok_or_else(|| Defer::Config("brain roots biçimi".into()))?;
    Ok(roots
        .iter()
        .map(|r| posix_join(r, name))
        .find(|d| !name.is_empty() && crate::kb::exists(&Path::new(d).join(".git")))
        .unwrap_or_else(|| path.to_string()))
}

/// `worktreePath(cfg, repo, id)` (POSIX): `{repo}` yerine repo, sondaki ayırıcılar atılır, `/<id>` eklenir.
pub fn worktree_path(wt_dir: &str, repo: &str, id: &str) -> String {
    let base = wt_dir.split("{repo}").collect::<Vec<_>>().join(repo);
    format!("{}/{id}", base.trim_end_matches(['\\', '/']))
}

/// Pipeline görevi için `integration_worktrees` değeri; `Ok(None)` = alan yazılmaz (pipeline değil ya da TS catch yolu).
/// Her öğe `{"project","repo","branch","worktree"}` sırasıyla.
pub fn integration_worktrees(
    kb: &KbPaths,
    cfg: &ConfigView,
    t: &Task,
    all: &[Task],
) -> Result<Option<Value>, Defer> {
    if t.str_field("kind") != Some("pipeline") {
        return Ok(None);
    }
    if cfg!(windows) {
        return Err(Defer::Config(
            "integration_worktrees: Windows yolları".into(),
        ));
    }
    let id = t.str_field("id").unwrap_or_default();
    // TS çatıyı `getTask(id)` ile yeniden bulur: aynı ID'li ikinci dosya varsa hangisini seçtiğinden emin değiliz
    if all.iter().filter(|x| x.str_field("id") == Some(id)).count() != 1 {
        return Err(Defer::Record(format!("{id}: görev dosyası tekil değil")));
    }
    // getTask dosyayı ADINDAN bulur (findMdFile: canlı `<id>.md`, sonra arşiv ayları): çatı kendi adlı tek dosyada
    // olmalı, aynı adlı başka dosya/dizin olmamalı — yoksa TS başka kaydı okur ya da fırlatır (alan yazılmaz)
    let name = format!("{id}.md");
    let own = t.file.file_name().and_then(|n| n.to_str()) == Some(name.as_str());
    let same_name = all
        .iter()
        .filter(|x| x.file.file_name().and_then(|n| n.to_str()) == Some(name.as_str()))
        .count();
    let live = kb.tasks.join(&name);
    if !own || same_name != 1 || (t.file != live && crate::kb::exists(&live)) {
        return Err(Defer::Record(format!(
            "{id}: çatı kendi adlı dosyada değil ({})",
            t.file.display()
        )));
    }
    let mut projects: Vec<&str> = vec![t.str_field("project").unwrap_or_default()];
    for c in all.iter().filter(|x| x.str_field("parent") == Some(id)) {
        let p = c.str_field("project").unwrap_or_default();
        if !projects.contains(&p) {
            projects.push(p);
        }
    }
    let wt_dir = cfg
        .worktree_dir()
        .ok_or_else(|| Defer::Config("worktreeDir dizgi değil".into()))?;
    let branch = format!("vlad/{id}");
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for project in projects {
        // TS `join(projects, project + ".md")` adı denetlemez; ayırıcısız ad iki tarafta aynı dosyaya çözülür
        // (`join`'in sözcüksel `..` normalleştirmesi yalnız ayırıcıyla devreye girer → ayırıcılı ad defer)
        if project.contains(['/', '\\', '\0']) {
            return Err(Defer::Config(format!(
                "proje adı yol olarak belirsiz: {project}"
            )));
        }
        if !crate::kb::exists(&kb.projects.join(format!("{project}.md"))) {
            continue;
        }
        let repo = project_path(kb, cfg, project)?;
        let worktree = worktree_path(wt_dir, &repo, id);
        if seen.contains(&worktree) {
            continue;
        }
        seen.push(worktree.clone());
        let mut o = Obj::new();
        o.set("project", Value::Str(project.to_string()));
        o.set("repo", Value::Str(repo));
        o.set("branch", Value::Str(branch.clone()));
        o.set("worktree", Value::Str(worktree));
        out.push(Value::Obj(o));
    }
    Ok(Some(Value::Arr(out)))
}

#[cfg(test)]
pub mod fixture {
    use crate::env::Env;
    use crate::kb::testutil::TempDir;
    use crate::paths::{kb_paths, ConfigView, KbPaths};

    /// Geçici VLAD kökü: depo şemaları kopyalanır, kb `<home>/kb`.
    pub struct Home {
        pub dir: TempDir,
        pub kb: KbPaths,
    }
    impl Home {
        pub fn new(tag: &str) -> Home {
            let dir = TempDir::new(tag);
            for k in ["task", "finding", "project", "role"] {
                let src = format!(
                    "{}/../../schemas/{k}.schema.json",
                    env!("CARGO_MANIFEST_DIR")
                );
                dir.write(
                    &format!("schemas/{k}.schema.json"),
                    &std::fs::read_to_string(src).unwrap(),
                );
            }
            std::fs::create_dir_all(dir.path().join("kb/tasks")).unwrap();
            let kb = kb_paths(dir.path(), &Env::default(), &ConfigView::default()).unwrap();
            Home { dir, kb }
        }
        /// `tasks/<rel>` görev dosyası; `extra` ek frontmatter satırları.
        pub fn task(&self, rel: &str, id: &str, extra: &str, body: &str) {
            let base = format!(
                "id: {id}\nproject: vlad\ntitle: başlık {id}\nkind: dev\nstate: running\nautonomy: commit\ncreated: 2026-11-28T10:00:00+03:00\nupdated: 2026-11-28T10:00:00+03:00"
            );
            let key = |l: &str| l.split(':').next().unwrap_or("").to_string();
            let over: Vec<&str> = extra.lines().filter(|l| !l.is_empty()).collect();
            let mut lines: Vec<String> = base
                .lines()
                .map(|l| {
                    over.iter()
                        .find(|o| key(o) == key(l))
                        .map_or(l.to_string(), |o| o.to_string())
                })
                .collect();
            lines.extend(
                over.iter()
                    .filter(|o| !base.lines().any(|l| key(l) == key(o)))
                    .map(|o| o.to_string()),
            );
            self.dir.write(
                &format!("kb/tasks/{rel}"),
                &format!("---\n{}\n---\n\n{body}", lines.join("\n")),
            );
        }
        pub fn role(&self, slug: &str, fm: &str) {
            self.dir.write(
                &format!("roles/{slug}.md"),
                &format!("---\n{fm}\n---\n\nrol\n"),
            );
        }
        pub fn card(&self, slug: &str, path: &str) {
            self.dir.write(
                &format!("kb/projects/{slug}.md"),
                &format!("---\nslug: {slug}\nname: {slug}\npath: {path}\nstack: []\nstatus: active\nautonomy: commit\nlast_activity: null\nlast_scanned: null\n---\n\n## Durum özeti\n"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::Home;
    use super::*;
    use crate::json::stringify;

    fn ids(v: &[Task]) -> Vec<String> {
        v.iter()
            .map(|t| t.str_field("id").unwrap().to_string())
            .collect()
    }
    fn f(state: Option<&str>, project: Option<&str>, parent: Option<&str>) -> TaskFilter {
        TaskFilter {
            state: state.map(|s| s.split(',').map(str::to_string).collect()),
            project: project.map(str::to_string),
            parent: parent.map(str::to_string),
        }
    }

    #[test]
    fn posix_join_matches_node() {
        // node path.posix.join çıktıları
        for (a, b, want) in [
            ("/Users/x/dev", "vlad", "/Users/x/dev/vlad"),
            ("/Users/x/dev/", "vlad", "/Users/x/dev/vlad"),
            ("dev", "vlad", "dev/vlad"),
            ("", "vlad", "vlad"),
            ("/a/../b", "c", "/b/c"),
            ("//a//b/", "c", "/a/b/c"),
            ("../x", "y", "../x/y"),
            ("/", "a", "/a"),
            ("a/./b", "..", "a"),
            ("C:\\dev", "app", "C:\\dev/app"),
            ("/a", "", "/a"),
            ("", "", "."),
        ] {
            assert_eq!(posix_join(a, b), want, "{a:?} {b:?}");
        }
        assert_eq!(repo_name_of("C:\\dev\\app\\"), "app");
        assert_eq!(repo_name_of("/"), "");
    }

    #[test]
    fn list_tasks_filters_after_validation() {
        let h = Home::new("tl");
        h.task(
            "T20261128-02.md",
            "T20261128-02",
            "state: done\nparent: T20261128-09",
            "b",
        );
        h.task(
            "archive/2026-11/T20261128-01.md",
            "T20261128-01",
            "project: x",
            "a",
        );
        h.task("T20261128-03.md", "T20261128-03", "", "c");
        assert_eq!(
            ids(&list_tasks(&h.kb, &f(None, None, None)).unwrap()),
            ["T20261128-01", "T20261128-02", "T20261128-03"]
        );
        assert_eq!(
            ids(&list_tasks(&h.kb, &f(Some("done,running"), Some("vlad"), None)).unwrap()),
            ["T20261128-02", "T20261128-03"]
        );
        assert_eq!(
            ids(&list_tasks(&h.kb, &f(None, None, Some("T20261128-09"))).unwrap()),
            ["T20261128-02"]
        );
        let t = &list_tasks(&h.kb, &f(Some("done"), None, None)).unwrap()[0];
        assert_eq!(t.last_log, None); // gövde "b": İlerleme bölümü yok
                                      // bellek: gövde saklanmaz, yalnız `## İlerleme`'nin son dolu satırı (task idle `last_log`)
        h.task(
            "T20261128-05.md",
            "T20261128-05",
            "",
            "## İlerleme\n- a\n- son\n\n## Sorular\nq",
        );
        let t5 = list_tasks(&h.kb, &TaskFilter::default()).unwrap();
        let t5 = t5
            .iter()
            .find(|t| t.str_field("id") == Some("T20261128-05"))
            .unwrap();
        assert_eq!(t5.last_log.as_deref(), Some("- son"));
        // filtre dışındaki bozuk dosya da defer eder (TS uyarısı)
        h.task("T20261128-04.md", "T20261128-04", "state: nope", "");
        assert_eq!(
            list_tasks(&h.kb, &f(Some("done"), None, None))
                .unwrap_err()
                .code(),
            "schema"
        );
        h.dir.write("kb/tasks/T20261128-04.md", "frontmatter yok");
        assert_eq!(
            list_tasks(&h.kb, &f(None, None, None)).unwrap_err().code(),
            "yaml"
        );
    }

    #[test]
    fn model_info_follows_get_role() {
        let h = Home::new("mi");
        h.role(
            "developer",
            "slug: developer\ntitle: Dev\nkind: executor\nsummary: s\nmodel: sonnet",
        );
        h.role(
            "advisor",
            "slug: advisor\ntitle: Adv\nkind: advisory\nsummary: s\nmodel: opus",
        );
        h.role(
            "wrong",
            "slug: other\ntitle: W\nkind: executor\nsummary: s\nmodel: haiku",
        );
        h.role(
            "bad",
            "slug: bad\ntitle: B\nkind: nope\nsummary: s\nmodel: haiku",
        );
        h.role(
            "weird",
            "slug: weird\ntitle: W\nkind: executor\nsummary: |\n  blok\nmodel: haiku",
        );
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            h.dir.path().join("roles/developer.md"),
            h.dir.path().join("roles/link.md"),
        )
        .unwrap();
        let mut cache = RoleCache::default();
        let mi = |extra: &str, cache: &mut RoleCache| {
            h.task("T20261128-01.md", "T20261128-01", extra, "");
            let t = list_tasks(&h.kb, &TaskFilter::default()).unwrap().remove(0);
            model_info(&h.kb, cache, &t)
                .map(|(r, e)| format!("{} {}", stringify(&r), stringify(&e)))
        };
        assert_eq!(
            mi("role: developer", &mut cache).unwrap(),
            r#""sonnet" "sonnet""#
        );
        assert_eq!(
            mi("role: developer\nmodel: haiku", &mut cache).unwrap(),
            r#""sonnet" "haiku""#
        );
        assert_eq!(mi("role: finans", &mut cache).unwrap(), r#""opus" "opus""#);
        assert_eq!(mi("model: haiku", &mut cache).unwrap(), r#"null "haiku""#);
        for role in [
            "yok",
            "wrong",
            "bad",
            "link",
            "../roles/developer",
            "Developer",
            "\"\"",
        ] {
            assert_eq!(
                mi(&format!("role: {role}"), &mut cache).unwrap(),
                "null null",
                "{role}"
            );
        }
        assert_eq!(mi("role: weird", &mut cache).unwrap_err().code(), "yaml");
    }

    #[test]
    fn integration_worktrees_like_ts() {
        let h = Home::new("iw");
        let root = h.dir.path().join("dev");
        std::fs::create_dir_all(root.join("app/.git")).unwrap();
        std::fs::create_dir_all(root.join("vlad")).unwrap();
        h.card("vlad", root.join("vlad").to_str().unwrap());
        h.card("app", "C:\\dev\\app");
        h.task("T20261128-10.md", "T20261128-10", "kind: pipeline", "");
        h.task(
            "T20261128-11.md",
            "T20261128-11",
            "parent: T20261128-10\nproject: app",
            "",
        );
        h.task(
            "T20261128-12.md",
            "T20261128-12",
            "parent: T20261128-10\nproject: gone",
            "",
        );
        h.task(
            "T20261128-13.md",
            "T20261128-13",
            "parent: T20261128-10",
            "",
        );
        let all = list_tasks(&h.kb, &TaskFilter::default()).unwrap();
        let roots = root.to_str().unwrap();
        let cfg = |c: &str| {
            let crate::json::Value::Obj(raw) = crate::json::parse(c).unwrap() else {
                panic!()
            };
            ConfigView { raw }
        };
        let with_brain = cfg(&format!(
            r#"{{"brain":"mac","machines":[{{"name":"mac","agent":{{}},"roots":["{roots}/"]}}]}}"#
        ));
        let got = integration_worktrees(&h.kb, &with_brain, &all[0], &all)
            .unwrap()
            .unwrap();
        let v = root.join("vlad");
        let v = v.to_str().unwrap();
        assert_eq!(
            stringify(&got),
            format!(
                r#"[{{"project":"vlad","repo":"{v}","branch":"vlad/T20261128-10","worktree":"{v}-wt/T20261128-10"}},{{"project":"app","repo":"{roots}/app","branch":"vlad/T20261128-10","worktree":"{roots}/app-wt/T20261128-10"}}]"#
            )
        );
        // brain yoksa kart yolu olduğu gibi; worktreeDir {repo}'suz mutlak yol → aynı worktree tek kez
        let plain = cfg(r#"{"worktreeDir":"/wt//"}"#);
        assert_eq!(
            stringify(
                &integration_worktrees(&h.kb, &plain, &all[0], &all)
                    .unwrap()
                    .unwrap()
            ),
            format!(
                r#"[{{"project":"vlad","repo":"{v}","branch":"vlad/T20261128-10","worktree":"/wt/T20261128-10"}}]"#
            )
        );
        assert_eq!(
            integration_worktrees(&h.kb, &plain, &all[1], &all).unwrap(),
            None
        );
        // ASCII dışı ad TS gibi (kartı yoksa atlanır); ayırıcılı ad `join` normalleştirmesi yüzünden defer
        h.task(
            "T20261128-14.md",
            "T20261128-14",
            "parent: T20261128-10\nproject: çğü-proje",
            "",
        );
        let all = list_tasks(&h.kb, &TaskFilter::default()).unwrap();
        assert!(integration_worktrees(&h.kb, &plain, &all[0], &all).is_ok());
        h.task(
            "T20261128-15.md",
            "T20261128-15",
            "parent: T20261128-10\nproject: ../vlad",
            "",
        );
        let all = list_tasks(&h.kb, &TaskFilter::default()).unwrap();
        assert_eq!(
            integration_worktrees(&h.kb, &plain, &all[0], &all)
                .unwrap_err()
                .code(),
            "config"
        );
    }

    #[test]
    fn integration_worktrees_defers_when_parent_not_in_own_file() {
        // TS çatıyı getTask(id) ile dosya ADINDAN bulur (findMdFile); `zz.md` içindeki çatıyı bulamaz → alan yok
        let h = Home::new("iwf");
        h.card("vlad", "/nonexistent/vlad");
        h.task("zz.md", "T20261128-10", "kind: pipeline", "");
        let all = list_tasks(&h.kb, &TaskFilter::default()).unwrap();
        let plain = ConfigView {
            raw: crate::json::Obj::new(),
        };
        assert_eq!(
            integration_worktrees(&h.kb, &plain, &all[0], &all)
                .unwrap_err()
                .code(),
            "record"
        );
    }
}
