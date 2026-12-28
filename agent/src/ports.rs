//! What the Ports panel lists: the programs of this user that listen on a TCP
//! port, and the containers Docker has, running or stopped. It only looks, and
//! nothing here stops or starts anything.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use whatadiff_protocol::{Listener, ListenerKind, Ports};

use crate::git::Repo;

/// Ports of databases.
const DATABASE: [u16; 8] = [1433, 1521, 3306, 5432, 6379, 11211, 27017, 33060];
/// Other ports a browser cannot open, of SSH, DNS and queues.
const NOT_WEB: [u16; 4] = [22, 53, 5672, 9092];
/// How the images of databases are named, for a stopped container, which shows no port.
const DATABASE_IMAGES: [&str; 14] = [
    "postgres", "postgresql", "postgis", "pgvector", "timescaledb", "mssql", "azure-sql-edge", "mysql", "mariadb", "mongo", "mongodb", "redis",
    "valkey", "memcached",
];

fn is_web(port: u16) -> bool {
    !DATABASE.contains(&port) && !NOT_WEB.contains(&port)
}

/// Whether a part of the image's name is a database: `mcr.microsoft.com/mssql/server:2022` is, `mongo-express` is not.
fn is_database_image(image: &str) -> bool {
    image.split('/').any(|part| DATABASE_IMAGES.contains(&part.split([':', '@']).next().unwrap_or(part)))
}

/// Asking Docker costs about twenty times what reading `/proc` does, so its
/// answer is kept this long while no port opens or closes.
const DOCKER_KEPT: Duration = Duration::from_secs(15);

type Containers = Result<Vec<Listener>, Option<String>>;

/// The last answer of Docker, and the open ports it was given under.
struct Kept {
    at: Instant,
    open: BTreeSet<u16>,
    /// The ports were the same one question earlier. A container opens its port
    /// a moment before Docker calls it running, so a change is asked about twice.
    settled: bool,
    containers: Containers,
}

fn kept_containers(root: &Path, open: BTreeSet<u16>) -> Containers {
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|broken| broken.into_inner());
    let same = kept.as_ref().is_some_and(|kept| kept.open == open);
    if let Some(kept) = kept.as_ref().filter(|kept| same && kept.settled && kept.at.elapsed() < DOCKER_KEPT) {
        return kept.containers.clone();
    }
    let containers = containers(root);
    *kept = Some(Kept { at: Instant::now(), open, settled: same, containers: containers.clone() });
    containers
}

pub fn ports(repo: &Repo) -> Ports {
    let sockets = sockets();
    let mut listeners = processes(&repo.root, &sockets);
    let docker = match kept_containers(&repo.root, sockets.values().copied().collect()) {
        Ok(containers) => {
            listeners.extend(containers);
            None
        }
        Err(message) => message,
    };
    let order = |l: &Listener| (!l.here, !l.running, l.port.is_none(), l.port, l.name.clone());
    listeners.sort_by_key(order);
    Ports { listeners, docker }
}

/// The listening sockets in the text of `/proc/net/tcp`, as inode and port.
fn listening(table: &str) -> impl Iterator<Item = (u64, u16)> + '_ {
    const LISTEN: &str = "0A";
    table.lines().skip(1).filter_map(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if *fields.get(3)? != LISTEN {
            return None;
        }
        let port = u16::from_str_radix(fields.get(1)?.rsplit_once(':')?.1, 16).ok()?;
        Some((fields.get(9)?.parse().ok()?, port))
    })
}

/// Every listening TCP socket of this machine, by inode, with its port.
fn sockets() -> HashMap<u64, u16> {
    ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|table| std::fs::read_to_string(table).ok())
        .flat_map(|table| listening(&table).collect::<Vec<_>>())
        .collect()
}

/// The programs that listen on a port. `/proc` only shows the open files of
/// this user's programs, so what belongs to the system stays out.
fn processes(root: &Path, sockets: &HashMap<u64, u16>) -> Vec<Listener> {
    // One program per port: a child that inherited the socket has a higher pid.
    let mut owners: BTreeMap<u16, u32> = BTreeMap::new();
    let pids = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok());
    for pid in pids {
        for file in std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten() {
            let Ok(link) = std::fs::read_link(file.path()) else { continue };
            let inode = link.to_str().and_then(|link| link.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok());
            if let Some(port) = inode.and_then(|inode: u64| sockets.get(&inode)) {
                owners.entry(*port).and_modify(|owner| *owner = pid.min(*owner)).or_insert(pid);
            }
        }
    }
    owners
        .into_iter()
        .map(|(port, pid)| {
            let folder = std::fs::read_link(format!("/proc/{pid}/cwd")).unwrap_or_default();
            let (here, place) = place(root, &folder);
            let kind = if DATABASE.contains(&port) { ListenerKind::Database } else { ListenerKind::Process };
            Listener { port: Some(port), name: program(pid), place, here, web: is_web(port), running: true, state: String::new(), kind }
        })
        .collect()
}

fn arguments(pid: u32) -> Vec<String> {
    let bytes = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    String::from_utf8_lossy(&bytes).split('\0').map(|part| part.trim().to_owned()).filter(|part| !part.is_empty()).collect()
}

fn program(pid: u32) -> String {
    let name = label(&arguments(pid));
    // Next renames the process that listens. The command that was typed is its parent.
    if name.starts_with("next-server") {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let parent = status.lines().find_map(|line| line.strip_prefix("PPid:")?.trim().parse().ok());
        if let Some(command) = parent.map(|parent| label(&arguments(parent))).filter(|command| command.starts_with("next")) {
            return command;
        }
    }
    name
}

/// A command line in the words it was typed with: `node /…/.bin/next dev` is "next dev".
fn label(arguments: &[String]) -> String {
    let base = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
    let Some((first, rest)) = arguments.split_first() else { return "unknown".into() };
    let program = base(first);
    let runtime = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    let mut words = rest.iter().skip_while(|word| word.starts_with('-'));
    let script = match runtime {
        "node" | "bun" | "deno" | "python" | "ruby" => words.next(),
        _ => None,
    };
    let Some(script) = script else { return program };
    // `node_modules/vite/bin/vite.js` and the like.
    let script = base(script);
    let script = script.rsplit_once('.').map_or(script.as_str(), |(name, end)| if matches!(end, "js" | "mjs" | "cjs") { name } else { &script }).to_owned();
    match words.next().filter(|word| !word.starts_with('-') && !word.contains('/')) {
        Some(word) => format!("{script} {word}"),
        None => script,
    }
}

/// Whether `folder` is in the repo at `root`, and the words that say where it
/// is: the folder inside this repo, or the name of the other repo.
fn place(root: &Path, folder: &Path) -> (bool, String) {
    if let Ok(inside) = folder.strip_prefix(root) {
        return (true, inside.to_string_lossy().into_owned());
    }
    let repo = folder.ancestors().find(|folder| folder.join(".git").exists());
    let name = repo.and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned());
    (false, name.unwrap_or_default())
}

/// The containers, one entry per port they publish. `Err(None)` when Docker is not installed.
fn containers(root: &Path) -> Containers {
    const FORMAT: &str = "{{.Names}}\t{{.Image}}\t{{.Ports}}\t{{.State}}\t{{.Status}}\t{{.Label \"com.docker.compose.project.working_dir\"}}";
    let output = Command::new("docker").args(["ps", "--all", "--format", FORMAT]).stdin(Stdio::null()).output().map_err(|_| None)?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(Some(error.lines().next().unwrap_or("Docker did not answer.").to_owned()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).lines().flat_map(|line| container(root, line)).collect())
}

fn container(root: &Path, line: &str) -> Vec<Listener> {
    let mut fields = line.split('\t');
    let mut field = || fields.next().unwrap_or_default().to_owned();
    let (name, image, ports, running, state, folder) = (field(), field(), field(), field() == "running", field(), PathBuf::from(field()));
    let (here, repo) = if folder.as_os_str().is_empty() { (false, String::new()) } else { place(root, &folder) };
    let published = published(&ports);
    let database = is_database_image(&image) || published.values().any(|inside| DATABASE.contains(inside));
    let kind = if database { ListenerKind::Database } else { ListenerKind::Container };
    let place = if here || repo.is_empty() { image } else { format!("{repo} · {image}") };
    let entry = |port, web| Listener {
        port,
        name: name.clone(),
        place: place.clone(),
        here,
        web: web && running,
        running,
        state: state.clone(),
        kind,
    };
    if published.is_empty() {
        return vec![entry(None, false)];
    }
    published.into_iter().map(|(outside, inside)| entry(Some(outside), is_web(inside))).collect()
}

/// Reads `0.0.0.0:8080->80/tcp, [::]:8080->80/tcp, 9000/tcp` as the ports open
/// on this machine, each with the container's own port. Docker writes a run of ports as `8000-8002`.
fn published(text: &str) -> BTreeMap<u16, u16> {
    let run = |text: &str| -> Option<(u16, u16)> {
        let (first, last) = text.split_once('-').unwrap_or((text, text));
        Some((first.parse().ok()?, last.parse().ok()?))
    };
    text.split(", ")
        .filter_map(|part| {
            let (outside, inside) = part.strip_suffix("/tcp")?.split_once("->")?;
            Some((run(outside.rsplit_once(':')?.1)?, run(inside)?))
        })
        .flat_map(|(outside, inside)| (outside.0..=outside.1).zip(inside.0..=inside.1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn a_command_is_named_as_it_was_typed() {
        assert_eq!(label(&words("node /r/node_modules/.bin/next dev")), "next dev");
        assert_eq!(label(&words("/usr/bin/node /r/node_modules/vite/bin/vite.js --port 5173")), "vite");
        assert_eq!(label(&words("python3.12 -m http.server 8000")), "http.server 8000");
        assert_eq!(label(&words("/home/x/bin/api --verbose")), "api");
        assert_eq!(label(&["next-server (v16.2.11)".to_owned()]), "next-server (v16.2.11)");
    }

    #[test]
    fn only_listening_sockets_count() {
        let table = "  sl  local_address rem_address st\n\
            0: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000 1000 0 21192 1\n\
            1: 0100007F:1F90 0100007F:9999 01 00000000:00000000 00:00000000 00000000 1000 0 21193 1\n";
        assert_eq!(listening(table).collect::<Vec<_>>(), [(21192, 3000)]);
    }

    #[test]
    fn published_ports_are_read_once_each() {
        let ports = published("0.0.0.0:8080->80/tcp, [::]:8080->80/tcp, 9000/tcp, 0.0.0.0:53->53/udp, 127.0.0.1:7000-7001->6000-6001/tcp");
        assert_eq!(ports.into_iter().collect::<Vec<_>>(), [(7000, 6000), (7001, 6001), (8080, 80)]);
    }

    #[test]
    fn a_compose_container_belongs_to_its_repo() {
        let line = "db\tpostgres:18\t0.0.0.0:5433->5432/tcp\trunning\tUp 2 hours\t/r/app";
        let [here] = &container(Path::new("/r/app"), line)[..] else { panic!() };
        assert!(here.here && !here.web && here.port == Some(5433));
        assert!(!container(Path::new("/r/other"), line)[0].here);
        assert!(!container(Path::new("/r/app"), "db\tpostgres:18\t\trunning\tUp 1 second\t")[0].here);
    }

    #[test]
    fn a_database_is_known_by_its_image_or_its_port() {
        let kind = |line: &str| container(Path::new("/r"), line)[0].kind;
        assert_eq!(kind("a\tmcr.microsoft.com/mssql/server:2022-latest\t\texited\tExited (0)\t"), ListenerKind::Database);
        assert_eq!(kind("a\tour-own-image\t0.0.0.0:5433->5432/tcp\trunning\tUp\t"), ListenerKind::Database);
        assert_eq!(kind("a\tmongo-express:1\t0.0.0.0:8081->8081/tcp\trunning\tUp\t"), ListenerKind::Container);
    }

    #[test]
    fn a_stopped_container_is_listed_and_cannot_be_opened() {
        let line = "web\tnginx\t0.0.0.0:8080->80/tcp\texited\tExited (255) 6 weeks ago\t/r/app";
        let [web] = &container(Path::new("/r/app"), line)[..] else { panic!() };
        assert!(web.here && !web.running && !web.web && web.state == "Exited (255) 6 weeks ago");
    }
}
