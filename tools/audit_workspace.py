#!/usr/bin/env python3
"""Static audit of the Cargo workspace and the release workflow, without running cargo.

Checks (exit status 1 on any error):
  1. Every Cargo.toml parses as strict TOML; no NUL/control bytes, no leftover rebrand markers, no filmcraft names.
  2. Workspace members exist; every path dependency exists and its package name matches the dependency key.
  3. Every `workspace = true` dependency has an entry in the root [workspace.dependencies].
  4. Cargo.lock agrees with the manifests: local packages, their versions and their dependency names.
  5. Every requested feature exists in the dependency it is requested from (path deps and the
     craft-libs / egui sources when they are present locally).
  6. Rust sources only import crates that the owning crate declares (or std/core/alloc and its own modules).
  7. The release workflow: YAML parses, the triggers are present, cargo commands, the paths it reads exist,
     the `-p` package names exist, and the wasm-bindgen CLI version matches Cargo.lock.

Usage: python3 tools/audit_workspace.py [--craft-src DIR] [--egui-src DIR]
"""
import argparse
import subprocess
import json
import pathlib
import re
import sys
import tomllib

import yaml

ROOT = pathlib.Path(__file__).resolve().parent.parent
errors = []
warnings = []


def err(msg):
    errors.append(msg)


def warn(msg):
    warnings.append(msg)


def read_text(path):
    return path.read_bytes().decode("utf-8")


def load_toml(path):
    raw = path.read_bytes()
    if b"\x00" in raw:
        err(f"{path.relative_to(ROOT)}: byte nulo")
    text = raw.decode("utf-8").replace("\x00", "")  # tolerate only for the marker scan below
    if re.search(r"CRAFT[A-Z]*FMT|\^@", text):
        err(f"{path.relative_to(ROOT)}: marcador de rebrand")
    if re.search(r"^\s*\"?filmcraft[-_]", text, re.IGNORECASE | re.MULTILINE):
        err(f"{path.relative_to(ROOT)}: nome de dependência 'filmcraft-*'")
    try:
        return tomllib.loads(raw.decode("utf-8"))
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as e:
        err(f"{path.relative_to(ROOT)}: TOML inválido: {e}")
        return None


def dep_name(key, spec):
    return spec.get("package", key) if isinstance(spec, dict) else key


def iter_deps(table):
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        for key, spec in table.get(section, {}).items():
            yield section, key, spec
    for tname, tval in table.get("target", {}).items():
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            for key, spec in tval.get(section, {}).items():
                yield f"target.{tname}.{section}", key, spec


def build_source_index(roots):
    """Maps package name -> directory for every Cargo.toml under the given local checkouts."""
    index = {}
    for base in roots:
        if not base.exists():
            continue
        for m in base.rglob("Cargo.toml"):
            if "target" in m.parts:
                continue
            try:
                t = tomllib.loads(m.read_bytes().decode("utf-8", "replace").replace("\x00", ""))
            except tomllib.TOMLDecodeError:
                continue
            name = t.get("package", {}).get("name")
            if name:
                index.setdefault(name, m.parent)
    return index


def features_of(pkg_dir):
    try:
        t = tomllib.loads((pkg_dir / "Cargo.toml").read_bytes().decode("utf-8", "replace").replace("\x00", ""))
    except tomllib.TOMLDecodeError:
        return set()
    feats = set(t.get("features", {}).keys())
    for section in ("dependencies",):
        for key, spec in t.get(section, {}).items():
            if isinstance(spec, dict) and spec.get("optional"):
                feats.add(key)
    return feats


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--craft-src", default="/tmp/craftsrc")
    ap.add_argument("--egui-src", default="/tmp/eguifork")
    args = ap.parse_args()
    source_index = build_source_index([pathlib.Path(args.craft_src), pathlib.Path(args.egui_src)])

    # ---- 1. manifests
    manifests = sorted(p for p in ROOT.rglob("Cargo.toml") if "target" not in p.parts and ".git" not in p.parts)
    parsed = {}
    for m in manifests:
        t = load_toml(m)
        if t is not None:
            parsed[m] = t
    if ROOT / "Cargo.toml" not in parsed:
        print(f"ERROS: {len(errors)}")
        for e in errors:
            print("  -", e)
        return 1
    root = parsed[ROOT / "Cargo.toml"]
    wsdeps = root.get("workspace", {}).get("dependencies", {})
    ws_version = root.get("workspace", {}).get("package", {}).get("version")
    print(f"[1] manifestos: {len(manifests)} | TOML válidos: {len(parsed)}")

    # ---- 2. members and path deps
    members = []
    for pattern in root.get("workspace", {}).get("members", []):
        hits = [p.parent for p in ROOT.glob(pattern + "/Cargo.toml")] if "*" in pattern else [ROOT / pattern]
        if not hits:
            err(f"membro sem Cargo.toml: {pattern}")
        for h in hits:
            if not (h / "Cargo.toml").exists():
                err(f"membro sem Cargo.toml: {h.relative_to(ROOT)}")
            else:
                members.append(h)
    pkg_by_dir = {}
    for m in manifests:
        t = parsed.get(m)
        if t and "package" in t:
            pkg_by_dir[m.parent] = t
    local_names = {t["package"]["name"]: d for d, t in pkg_by_dir.items()}
    print(f"[2] membros: {len(members)} | pacotes locais: {len(local_names)}")

    def spec_path_ok(base, key, spec):
        if isinstance(spec, dict) and "path" in spec:
            target = (base / spec["path"]).resolve()
            manifest = target / "Cargo.toml"
            if not manifest.exists():
                err(f"{base.relative_to(ROOT)}: dependência '{key}' aponta para caminho inexistente {spec['path']}")
                return None
            pkg = parsed.get(manifest)
            if pkg and dep_name(key, spec) != pkg["package"]["name"]:
                err(f"{base.relative_to(ROOT)}: '{key}' aponta para o pacote '{pkg['package']['name']}'")
            return target
        return None

    for key, spec in wsdeps.items():
        spec_path_ok(ROOT, key, spec)
    for d, t in pkg_by_dir.items():
        for section, key, spec in iter_deps(t):
            spec_path_ok(d, key, spec)
            if isinstance(spec, dict) and spec.get("workspace") is True and key not in wsdeps:
                err(f"{d.relative_to(ROOT)}: '{key}' usa workspace = true sem entrada em [workspace.dependencies]")

    # ---- 3. feature names requested from each dependency
    feat_checked = feat_skipped = 0
    for d, t in pkg_by_dir.items():
        for section, key, spec in iter_deps(t):
            if not isinstance(spec, dict):
                continue
            wanted = list(spec.get("features", []))
            base_spec = wsdeps.get(key, {}) if spec.get("workspace") is True else {}
            base_spec = base_spec if isinstance(base_spec, dict) else {}
            wanted = list(dict.fromkeys(list(base_spec.get("features", [])) + wanted))
            if not wanted:
                continue
            name = dep_name(key, base_spec if base_spec else spec)
            src = local_names.get(name)
            if src is None:
                src = source_index.get(name)
            if src is None:
                feat_skipped += 1
                continue
            feat_checked += 1
            have = features_of(src)
            for f in wanted:
                if f.startswith("dep:"):
                    continue
                head = f.split("/")[0].rstrip("?")
                if head not in have:
                    err(f"{d.relative_to(ROOT)}: feature '{f}' não existe em '{name}' ({src.name})")
    print(f"[3] features verificadas: {feat_checked} | dependências sem fonte local (não verificadas): {feat_skipped}")

    # ---- 4. Cargo.lock vs manifests
    lock = load_toml(ROOT / "Cargo.lock")
    lock_pkgs = {}
    if lock:
        for p in lock.get("package", []):
            lock_pkgs.setdefault(p["name"], []).append(p)
        for p in lock.get("package", []):
            for dep in p.get("dependencies", []):
                dn = dep.split(" ")[0]
                if dn not in lock_pkgs and dn not in {q["name"] for q in lock.get("package", [])}:
                    err(f"Cargo.lock: {p['name']} depende de '{dn}' sem [[package]]")
        locals_lock = {p["name"]: p for p in lock.get("package", []) if "source" not in p}
        for name, d in local_names.items():
            t = pkg_by_dir[d]
            if name not in locals_lock:
                err(f"Cargo.lock: pacote local '{name}' ausente")
                continue
            want_v = t["package"].get("version")
            if isinstance(want_v, dict):
                want_v = ws_version
            if locals_lock[name]["version"] != want_v:
                err(f"Cargo.lock: '{name}' versão {locals_lock[name]['version']} != manifesto {want_v}")
            want_deps = {dep_name(k, s if not (isinstance(s, dict) and s.get("workspace")) else wsdeps.get(k, s))
                         for _, k, s in iter_deps(t)}
            have_deps = {dep.split(" ")[0] for dep in locals_lock[name].get("dependencies", [])}
            if want_deps != have_deps:
                err(f"Cargo.lock: '{name}' dependências diferem: só no manifesto={sorted(want_deps - have_deps)} "
                    f"só no lock={sorted(have_deps - want_deps)}")
        stale = set(locals_lock) - set(local_names)
        if stale:
            err(f"Cargo.lock: entradas locais obsoletas: {sorted(stale)}")
        # every git source in a manifest must be pinned in the lock with the same rev
        for key, spec in wsdeps.items():
            if isinstance(spec, dict) and "git" in spec:
                name = dep_name(key, spec)
                srcs = [p.get("source", "") for p in lock.get("package", []) if p["name"] == name]
                if not any(spec["rev"] in s for s in srcs):
                    err(f"Cargo.lock: '{name}' não está fixado no rev {spec['rev'][:12]} do manifesto")
    print(f"[4] Cargo.lock: {len(lock_pkgs) if lock else 0} nomes | pacotes locais conferidos")

    # ---- 5. Rust imports
    std_names = {"std", "core", "alloc", "crate", "self", "super", "proc_macro", "test"}
    dep_names_by_pkg = {}
    for d, t in pkg_by_dir.items():
        names = set()
        for _, key, spec in iter_deps(t):
            resolved = dep_name(key, wsdeps.get(key, spec) if isinstance(spec, dict) and spec.get("workspace") else spec)
            names.add(key.replace("-", "_"))
            names.add(resolved.replace("-", "_"))
        names.add(t["package"]["name"].replace("-", "_"))
        dep_names_by_pkg[d] = names
    rust_files = [p for p in ROOT.rglob("*.rs") if "target" not in p.parts and ".git" not in p.parts]
    use_re = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:use|extern\s+crate)\s+(?:::)?([A-Za-z_][A-Za-z0-9_]*)", re.M)
    path_re = re.compile(r"(?<![A-Za-z0-9_:])((?:veloce|craft|filmcraft)_[a-z0-9_]+)::")
    ident_fc_re = re.compile(r"(?<![A-Za-z0-9_])filmcraft[_-][A-Za-z0-9_]+")
    mod_re = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)", re.M)
    owners = sorted(pkg_by_dir, key=lambda p: len(p.parts), reverse=True)
    # every module name declared anywhere in a crate's directory is a local module, whatever file declares it
    crate_mods = {}
    for f in rust_files:
        owner = next((o for o in owners if f.is_relative_to(o)), None)
        if owner is not None:
            crate_mods.setdefault(owner, set()).update(m.replace("-", "_") for m in mod_re.findall(read_text(f)))
    # aliases (`use x::y as name`) and macros (`macro_rules! name`) resolve names inside their crate
    alias_re = re.compile(r"\bas\s+([A-Za-z_][A-Za-z0-9_]*)\s*[;,}]")
    macro_re = re.compile(r"macro_rules!\s*([A-Za-z_][A-Za-z0-9_]*)")
    crate_names = {}
    for f in rust_files:
        owner = next((o for o in owners if f.is_relative_to(o)), None)
        if owner is None:
            continue
        body = read_text(f)
        crate_names.setdefault(owner, set()).update(alias_re.findall(body))
        crate_names.setdefault(owner, set()).update(macro_re.findall(body))
    import_count = 0
    text_mentions = 0
    for f in rust_files:
        text = read_text(f)
        owner = next((o for o in owners if f.is_relative_to(o)), None)
        if owner is None:
            continue
        in_code = [ln for ln in text.splitlines() if not ln.lstrip().startswith(("//", "///", "//!"))]
        code = "\n".join(in_code)
        if ident_fc_re.search(code):
            err(f"{f.relative_to(ROOT)}: identificador 'filmcraft_*' em código")
        if re.search(r"filmcraft", text, re.IGNORECASE):
            text_mentions += 1
        allowed = dep_names_by_pkg.get(owner, set()) | std_names | crate_mods.get(owner, set())
        allowed |= {x.replace("-", "_") for x in local_names}
        allowed |= crate_names.get(owner, set())
        for ident in use_re.findall(code):
            import_count += 1
            if ident[0].isupper() or ident.replace("-", "_") in allowed:
                continue
            err(f"{f.relative_to(ROOT)}: 'use {ident}' sem dependência declarada no crate")
        for ident in path_re.findall(code):
            if ident not in allowed:
                err(f"{f.relative_to(ROOT)}: caminho '{ident}::' sem dependência declarada no crate")
    if text_mentions:
        warn(f"{text_mentions} arquivo(s) .rs citam 'filmcraft' em comentários ou textos (sem efeito de compilação)")
    print(f"[5] arquivos .rs: {len(rust_files)} | imports conferidos: {import_count}")

    # ---- 6b. no --locked on cargo commands; exact pin for wasm-bindgen-cli
    wf_path = ROOT / ".github/workflows/release-all-packages.yml"
    wf_text = wf_path.read_text(encoding="utf-8") if wf_path.exists() else ""
    for ln_no, ln in enumerate(wf_text.splitlines(), 1):
        if re.search(r"\bcargo\b.*--locked", ln):
            err(f"{wf_path.relative_to(ROOT)}:{ln_no}: '--locked' em comando cargo")
    if re.search(r"cargo install wasm-bindgen-cli --version \"\$WB\"", wf_text):
        err(f"{wf_path.relative_to(ROOT)}: wasm-bindgen-cli sem pin exato (use '=$WB')")

    # ---- 6. workflow
    wf_path = ROOT / ".github/workflows/release-all-packages.yml"
    wf = yaml.safe_load(read_text(wf_path))
    on = wf.get(True, wf.get("on"))
    if not isinstance(on, dict) or "push" not in on or "main" not in (on["push"].get("branches") or []):
        err("workflow: falta 'push: branches: [main]'")
    if not isinstance(on, dict) or "workflow_dispatch" not in on:
        err("workflow: falta 'workflow_dispatch'")
    if wf.get("permissions", {}).get("contents") != "write":
        err("workflow: falta 'permissions: contents: write'")
    cargo_cmds = []
    package_names = set(local_names)
    for jn, job in wf["jobs"].items():
        for st in job.get("steps", []):
            run = st.get("run", "")
            for line in run.splitlines():
                if re.search(r"\bcargo\s+(build|test|check|clippy|run|xtask|install)\b", line):
                    cargo_cmds.append((jn, line.strip()))
                for m in re.finditer(r"-p\s+([A-Za-z0-9_-]+)", line):
                    if "cargo" in line and m.group(1) not in package_names:
                        err(f"workflow ({jn}): pacote '{m.group(1)}' não existe no workspace")
            for ref in re.findall(r"(?<![\w./-])((?:assets|packaging|xtask|apps|crates|\.cargo)/[A-Za-z0-9_./-]+)", run):
                ref = ref.rstrip("./")
                if "$" in ref or ref.endswith("/"):
                    continue
                if not (ROOT / ref).exists():
                    err(f"workflow ({jn}): caminho citado não existe: {ref}")
            if "--locked" in run and "wasm-bindgen-cli" not in run:
                err(f"workflow ({jn}): --locked em comando de build: {run.strip()[:80]}")
    for jn, line in cargo_cmds:
        print(f"    {jn}: {line}")
    for jn, job in wf["jobs"].items():
        for st in job.get("steps", []):
            w = st.get("with", {}) or {}
            for key in ("path", "files"):
                for ref in str(w.get(key, "")).split("\n"):
                    ref = ref.strip()
                    if ref and not ref.startswith("release-assets") and "*" not in ref and not ref.startswith("build"):
                        if not (ROOT / ref).exists():
                            err(f"workflow ({jn}): caminho em '{key}' não existe: {ref}")
    # the icon, template and manifest files the packaging steps copy or read
    for must in ("assets/app-icon/veloce.ico", "assets/app-icon/veloce.icns", "assets/app-icon/veloce-1024.png",
                 "assets/app-icon/hicolor/256x256/apps/ai.storyteller.veloce.png", "packaging/linux/ai.storyteller.veloce.desktop",
                 "packaging/linux/ai.storyteller.veloce.mime.xml", "packaging/macos/Info.plist.in", "README.md",
                 "xtask/src/main.rs", ".cargo/config.toml", "apps/veloce-web/web"):
        if not (ROOT / must).exists():
            err(f"caminho obrigatório ausente: {must}")
    desktop = read_text(ROOT / "packaging/linux/ai.storyteller.veloce.desktop")
    if not re.search(r"^Exec=veloce ", desktop, re.M) or not re.search(r"^TryExec=veloce$", desktop, re.M):
        err("packaging/linux/*.desktop: linhas Exec/TryExec não batem com o sed do workflow")
    plist = read_text(ROOT / "packaging/macos/Info.plist.in")
    for ph in ("@VERSION@", "@SHORT_VERSION@", "@BUILD_SHA@", "<string>Veloce Studio</string>"):
        if ph not in plist:
            err(f"packaging/macos/Info.plist.in: placeholder/valor ausente: {ph}")
    if "CFBundleExecutable" not in plist:
        err("Info.plist.in sem CFBundleExecutable")
    lock_text = (ROOT / "Cargo.lock").read_bytes().decode("utf-8", "replace")
    m = re.search(r'name = "wasm-bindgen"\nversion = "([^"]+)"', lock_text)
    x = re.search(r'const WASM_BINDGEN: &str = "([^"]+)";', read_text(ROOT / "xtask/src/main.rs"))
    if not m or not x or m.group(1) != x.group(1):
        err(f"wasm-bindgen: Cargo.lock={m.group(1) if m else None} xtask={x.group(1) if x else None}")
    print(f"[6] workflow: triggers={list(on.keys()) if isinstance(on, dict) else on} | jobs={list(wf['jobs'])}")


    # ---- 7. full-repo text scan, strict parsers, workflow paths, shell syntax
    TEXT_EXT = {".toml", ".rs", ".yml", ".yaml", ".iss", ".ps1", ".sh", ".json", ".md", ".plist", ".in", ".desktop", ".xml", ".txt"}
    marker_re = re.compile(r"CRAFT[A-Z]*FMT|\^@")
    scanned = 0
    for f in sorted(ROOT.rglob("*")):
        if not f.is_file() or any(part in {"target", ".git", "node_modules"} for part in f.parts):
            continue
        if f.suffix.lower() not in TEXT_EXT:
            continue
        scanned += 1
        raw = f.read_bytes()
        rel = f.relative_to(ROOT)
        if b"\x00" in raw:
            err(f"{rel}: byte NUL em arquivo de texto")
            continue
        try:
            body = raw.decode("utf-8")
        except UnicodeDecodeError:
            err(f"{rel}: não é UTF-8")
            continue
        if marker_re.search(body):
            err(f"{rel}: marcador de rebrand residual")
        if f.suffix == ".json":
            try:
                json.loads(body)
            except json.JSONDecodeError as e:
                err(f"{rel}: JSON inválido: {e}")
        if f.suffix in {".yml", ".yaml"}:
            try:
                yaml.safe_load(body)
            except yaml.YAMLError as e:
                err(f"{rel}: YAML inválido: {str(e).splitlines()[0]}")
    print(f"[7] varredura de texto: {scanned} arquivos")

    lock_path = ROOT / "Cargo.lock"
    try:
        tomllib.loads(lock_path.read_text(encoding="utf-8"))
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as e:
        err(f"Cargo.lock: TOML inválido: {e}")

    # every repo path the workflow names must exist (build outputs are excluded on purpose)
    generated = re.compile(r"^(target/|release-assets|build/|Veloce-Studio-v|\$)")
    path_tokens = re.findall(r"(?<![\w.$/-])((?:assets|packaging|crates|apps|xtask|tools)/[A-Za-z0-9_./-]+)", wf_text)
    checked = 0
    for tok in sorted(set(path_tokens)):
        tok = tok.rstrip("/.")
        if generated.match(tok):
            continue
        checked += 1
        if not (ROOT / tok).exists():
            err(f"workflow: caminho citado não existe: {tok}")
    print(f"[7] caminhos do workflow conferidos: {checked}")

    # bash syntax of every run: block
    try:
        wf_doc = yaml.safe_load(wf_text)
    except yaml.YAMLError:
        wf_doc = {}
    runs = []
    for jn, job in (wf_doc.get("jobs") or {}).items():
        for step in job.get("steps") or []:
            if isinstance(step, dict) and "run" in step and step.get("shell", "bash") == "bash":
                runs.append((jn, step.get("name", "?"), step["run"]))
    for jn, sn, script in runs:
        r = subprocess.run(["bash", "-n"], input=script, text=True, capture_output=True)
        if r.returncode != 0:
            err(f"workflow ({jn} / {sn}): sintaxe bash: {r.stderr.strip()}")
    print(f"[7] blocos bash validados (bash -n): {len(runs)}")

    print()
    for w in warnings:
        print("AVISO:", w)
    print(f"ERROS: {len(errors)}")
    for e in errors:
        print("  -", e)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
