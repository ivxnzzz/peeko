//! The names of your files, for the search. Only names are read, never what is inside.
use std::{collections::VecDeque, path::PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub path: String,
    /// The name in small letters
    low: String,
    /// Where the name starts in `path`
    cut: usize,
}

impl File {
    pub fn new(path: String) -> Self {
        let cut = path.rfind(['\\', '/']).map_or(0, |i| i + 1);
        Self { low: path[cut..].to_lowercase(), cut, path }
    }
    pub fn name(&self) -> &str {
        &self.path[self.cut..]
    }
    /// The folder it is in
    pub fn folder(&self) -> &str {
        let f = self.path[..self.cut].trim_end_matches(['\\', '/']);
        f.rsplit(['\\', '/']).next().unwrap_or(f)
    }
}

const SKIP: [&str; 6] = ["node_modules", "target", "__pycache__", "desktop.ini", "thumbs.db", "venv"];

/// Folders near the top come first, so a very large tree still gives the files you are likely to want.
pub fn walk(from: Vec<PathBuf>, most: usize, deep: usize) -> Vec<File> {
    let mut out = vec![];
    let mut todo: VecDeque<(PathBuf, usize)> = from.into_iter().map(|p| (p, 0)).collect();
    while let Some((dir, d)) = todo.pop_front() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with(['.', '~', '$']) || SKIP.contains(&name.as_str()) {
                continue;
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && d < deep {
                todo.push_back((e.path(), d + 1));
            } else if t.is_file() {
                out.push(File::new(e.path().to_string_lossy().into_owned()));
                if out.len() >= most {
                    return out;
                }
            }
        }
    }
    out
}

/// The best few, as places in the list.
pub fn find(all: &[File], q: &str, most: usize) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    if q.chars().count() < 2 {
        return vec![];
    }
    let mut hits: Vec<(u32, usize, usize)> = all
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let at = f.low.find(&q)?;
            let word = at > 0 && !f.low[..at].ends_with(|c: char| c.is_alphanumeric());
            Some((if at == 0 { 0 } else if word { 1 } else { 2 }, f.low.len(), i))
        })
        .collect();
    hits.sort();
    hits.into_iter().take(most).map(|h| h.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding() {
        let l: Vec<File> = ["C:\\u\\Docs\\Report-Q4.docx", "C:\\u\\Docs\\my report.pdf", "C:\\u\\Docs\\unreported.txt", "C:\\u\\Docs\\x.txt"].map(|s| File::new(s.into())).to_vec();
        assert_eq!(find(&l, "report", 5), [0, 1, 2]);
        assert!(find(&l, "r", 5).is_empty());
        assert_eq!((l[0].name(), l[0].folder()), ("Report-Q4.docx", "Docs"));
    }

    #[test]
    fn walking() {
        let d = std::env::temp_dir().join(format!("peeko-walk-{}", std::process::id()));
        for f in ["a.txt", "one/b.txt", "one/two/c.txt", "node_modules/no.txt", ".git/no.txt"] {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let names = |most, deep| walk(vec![d.clone(), d.join("missing")], most, deep).iter().map(|f| f.name().to_string()).collect::<Vec<_>>();
        assert_eq!(names(9, 9), ["a.txt", "b.txt", "c.txt"]);
        assert_eq!(names(9, 1), ["a.txt", "b.txt"]);
        assert_eq!(names(1, 9), ["a.txt"]);
        let _ = std::fs::remove_dir_all(d);
    }
}
