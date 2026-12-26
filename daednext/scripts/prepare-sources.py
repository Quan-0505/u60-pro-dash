"""Prepare exact public upstream revisions without touching an existing tree."""
import hashlib, json, pathlib, subprocess, sys

repo = pathlib.Path(__file__).resolve().parents[1]
lock = json.loads((repo / "source/upstream.json").read_text(encoding="utf-8"))
root = pathlib.Path(sys.argv[1]).resolve()
if root.exists():
    raise SystemExit("Destination already exists; refusing to overwrite")


def run(*args, cwd=None):
    subprocess.run(args, cwd=cwd, check=True)


for name, target in [("ui", root), ("core", root / "DaeNext")]:
    item = lock[name]
    run("git", "clone", item["repository"], str(target))
    run("git", "fetch", "origin", item["revision"], cwd=target)
    run("git", "checkout", "--detach", item["revision"], cwd=target)

patches = [
    ("sticky_patch_sha256", "sticky-ip-full.patch", False),
    ("sipa_rawip_patch_sha256", "sipa-rawip.patch", True),
    ("bpf_lpm_patch_sha256", "bpf-lpm-enomem-retry.patch", False),
    ("direct_tcp_traffic_patch_sha256", "direct-tcp-traffic-accounting.patch", False),
    ("kdae_sniffing_patch_sha256", "kdae-tls-http-sniffing-reassembly.patch", False),
    ("kdae_dns_tc_retry_patch_sha256", "kdae-dns-tc-tcp-retry.patch", False),
    ("kdae_routing_param_patch_sha256", "kdae-routing-param-validation.patch", False),
    ("kdae_disable_thp_patch_sha256", "kdae-disable-thp.patch", False),
]

for key, fname, unidiff_zero in patches:
    patch = repo / "patches" / fname
    expected = lock[key]
    actual = hashlib.sha256(patch.read_bytes()).hexdigest()
    assert actual == expected, f"Unexpected {fname}: got {actual}, expected {expected}"
    flags = ["--unidiff-zero"] if unidiff_zero else []
    run("git", "apply", *flags, "--check", str(patch), cwd=root / "DaeNext")
    run("git", "apply", *flags, str(patch), cwd=root / "DaeNext")


def normalized_text(path):
    return path.read_text(encoding="utf-8").replace("\r\n", "\n")


assert normalized_text(root / "DaeNext/crates/dae-outbound-core/src/sticky.rs") == normalized_text(
    repo / "source/sticky.rs"
)
print("Pinned Rust v3.3.0 UI/core and all 8 patches prepared successfully")
