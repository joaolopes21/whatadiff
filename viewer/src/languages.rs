//! Which language a file is written in, by its name. The ids are the ones
//! VS Code uses, which the icon theme's mapping also uses.

const BY_NAME: &[(&str, &str)] = &[
    ("dockerfile", "docker"), ("containerfile", "docker"), ("makefile", "make"), ("gnumakefile", "make"),
    (".gitignore", "ignore"), (".dockerignore", "ignore"), (".npmignore", "ignore"), (".gitattributes", "git"),
    (".gitmodules", "ini"), (".editorconfig", "ini"), (".bashrc", "shellscript"), (".zshrc", "shellscript"),
    (".profile", "shellscript"), ("cargo.lock", "toml"),
];

const BY_EXTENSION: &[(&str, &str)] = &[
    ("rs", "rust"), ("md", "markdown"), ("toml", "toml"), ("json", "json"), ("jsonc", "jsonc"), ("js", "javascript"),
    ("mjs", "javascript"), ("cjs", "javascript"), ("ts", "typescript"), ("mts", "typescript"), ("cts", "typescript"),
    ("tsx", "tsx"), ("jsx", "jsx"), ("css", "css"), ("scss", "scss"), ("less", "less"), ("html", "html"), ("htm", "html"),
    ("vue", "vue"), ("svelte", "svelte"), ("yml", "yaml"), ("yaml", "yaml"), ("sh", "shellscript"), ("bash", "shellscript"),
    ("zsh", "shellscript"), ("py", "python"), ("go", "go"), ("java", "java"), ("kt", "kotlin"), ("c", "c"), ("h", "c"),
    ("cpp", "cpp"), ("cc", "cpp"), ("hpp", "cpp"), ("cs", "csharp"), ("php", "php"), ("rb", "ruby"), ("swift", "swift"),
    ("lua", "lua"), ("sql", "sql"), ("xml", "xml"), ("svg", "xml"), ("xsd", "xml"), ("xsl", "xml"), ("csproj", "xml"),
    ("props", "xml"), ("targets", "xml"), ("ps1", "powershell"), ("psm1", "powershell"), ("bat", "bat"), ("cmd", "bat"),
    ("ini", "ini"), ("cfg", "ini"), ("conf", "ini"), ("env", "ini"), ("diff", "diff"), ("patch", "diff"),
    ("graphql", "graphql"), ("gql", "graphql"), ("bicep", "bicep"), ("tf", "terraform"), ("proto", "proto"),
    ("dockerfile", "docker"), ("mk", "make"), ("lock", "json"),
];

pub fn language_of(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let extension = lower.rsplit_once('.').map_or(lower.as_str(), |(_, extension)| extension);
    let find = |table: &[(&str, &'static str)], key: &str| table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
    find(BY_NAME, &lower).or_else(|| find(BY_EXTENSION, extension)).unwrap_or("plaintext")
}

/// The name the Status bar shows for a language id.
pub fn label(language: &str) -> String {
    const LABELS: &[(&str, &str)] = &[
        ("plaintext", "Plain Text"), ("javascript", "JavaScript"), ("typescript", "TypeScript"), ("tsx", "TypeScript JSX"),
        ("jsx", "JavaScript JSX"), ("shellscript", "Shell Script"), ("csharp", "C#"), ("cpp", "C++"), ("json", "JSON"),
        ("jsonc", "JSON with Comments"), ("css", "CSS"), ("scss", "SCSS"), ("html", "HTML"), ("xml", "XML"), ("sql", "SQL"),
        ("yaml", "YAML"), ("toml", "TOML"), ("php", "PHP"), ("ini", "Ini"), ("docker", "Dockerfile"), ("make", "Makefile"),
        ("powershell", "PowerShell"), ("bat", "Batch"), ("graphql", "GraphQL"), ("proto", "Protocol Buffers"),
        ("git", "Git Attributes"),
    ];
    match LABELS.iter().find(|(id, _)| *id == language) {
        Some((_, label)) => (*label).to_owned(),
        None => {
            let mut chars = language.chars();
            chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
        }
    }
}

/// The grammar that colors a language, when the Viewer carries one.
pub fn grammar(language: &str) -> Option<&'static str> {
    Some(match language {
        "rust" => "rust",
        "markdown" => "markdown",
        "toml" => "toml",
        "json" | "jsonc" => "json",
        "javascript" | "jsx" => "javascript",
        "typescript" => "typescript",
        "tsx" => "tsx",
        "css" | "scss" => "css",
        "html" => "html",
        "svelte" => "html",
        "yaml" => "yaml",
        "shellscript" => "bash",
        "python" => "python",
        "go" => "go",
        "java" => "java",
        "kotlin" => "kotlin",
        "c" => "c",
        "cpp" => "cpp",
        "csharp" => "csharp",
        "php" => "php",
        "ruby" => "ruby",
        "swift" => "swift",
        "lua" => "lua",
        "sql" => "sql",
        "diff" => "diff",
        "graphql" => "graphql",
        "proto" => "proto",
        "make" => "make",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_wins_over_its_extension() {
        assert_eq!(language_of("Cargo.lock"), "toml");
        assert_eq!(language_of("yarn.lock"), "json");
        assert_eq!(language_of("Dockerfile"), "docker");
        assert_eq!(language_of("main.RS"), "rust");
        assert_eq!(language_of("README"), "plaintext");
    }

    #[test]
    fn labels_follow_vs_code() {
        assert_eq!(label("tsx"), "TypeScript JSX");
        assert_eq!(label("rust"), "Rust");
    }
}
