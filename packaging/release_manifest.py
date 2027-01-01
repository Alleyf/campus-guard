#!/usr/bin/env python3
"""CampusGuard 发布清单生成与 Ed25519 签名（纯 Python 标准库，无第三方依赖）。

用法：
  python packaging/release_manifest.py keygen
  python packaging/release_manifest.py sign --key-hex <64位hex私钥种子> \
      --version 1.9.5 --tag v1.9.5 --assets-dir release-assets --output release.json

签名载荷必须与 crates/campus-core/src/update.rs 的 canonical_payload_bytes 保持一致：
  {"schema":1,"version":"...","tag":"...","assets":[{"name":"...","size":123,"sha256":"..."}]}
字段顺序固定，资产按 name 升序，紧凑 JSON（无空格），UTF-8。
"""
import argparse
import hashlib
import json
import os
import stat
import sys

# ---- Ed25519 (RFC 8032) 最小实现 ----
Q = 2**255 - 19
L = 2**252 + 27742317777372353535851937790883648493
D = -121665 * pow(121666, Q - 2, Q) % Q
I = pow(2, (Q - 1) // 4, Q)


def _xrecover(y):
    xx = (y * y - 1) * pow(D * y * y + 1, Q - 2, Q)
    x = pow(xx, (Q + 3) // 8, Q)
    if (x * x - xx) % Q != 0:
        x = (x * I) % Q
    if x % 2 != 0:
        x = Q - x
    return x


BY = 4 * pow(5, Q - 2, Q) % Q
BX = _xrecover(BY)
B = (BX, BY)
IDENT = (0, 1)


def _add(P, Qp):
    if P[0] is None or P[1] is None:
        return Qp
    if Qp[0] is None or Qp[1] is None:
        return P
    if P == IDENT:
        return Qp
    if Qp == IDENT:
        return P
    x1, y1 = P
    x2, y2 = Qp
    # 扭曲爱德华兹曲线（a = -1）仿射加法公式
    t = D * x1 * x2 % Q * y1 % Q * y2 % Q
    dx = 1 + t
    dy = 1 - t
    if dx % Q == 0 or dy % Q == 0:
        return IDENT
    x3 = (x1 * y2 + x2 * y1) * pow(dx, Q - 2, Q) % Q
    y3 = (y1 * y2 + x1 * x2) * pow(dy, Q - 2, Q) % Q
    return (x3, y3)


def _mul(P, e):
    R = (0, 1)
    A = P
    while e > 0:
        if e & 1:
            R = _add(R, A)
        A = _add(A, A)
        e >>= 1
    return R


def _encode_point(P):
    x, y = P
    bits = y | ((x & 1) << 255)
    return bits.to_bytes(32, "little")


def _secret_expand(seed: bytes):
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    return a, h[32:]


def ed25519_public(seed: bytes) -> bytes:
    a, _ = _secret_expand(seed)
    return _encode_point(_mul(B, a))


def ed25519_sign(seed: bytes, msg: bytes) -> bytes:
    a, prefix = _secret_expand(seed)
    pub = _encode_point(_mul(B, a))
    r = int.from_bytes(hashlib.sha512(prefix + msg).digest(), "little") % L
    R = _encode_point(_mul(B, r))
    k = int.from_bytes(hashlib.sha512(R + pub + msg).digest(), "little") % L
    S = (r + k * a) % L
    return R + S.to_bytes(32, "little")


def _self_test():
    # RFC 8032 TEST 1
    seed = bytes.fromhex(
        "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60"
    )
    pub = ed25519_public(seed).hex()
    sig = ed25519_sign(seed, b"").hex()
    assert pub == "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a", pub
    assert sig == (
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
        "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    ), sig


def canonical_payload(release: dict) -> bytes:
    assets = sorted(release["assets"], key=lambda a: a["name"])
    ordered = {
        "schema": release["schema"],
        "version": release["version"],
        "tag": release["tag"],
        "assets": [
            {"name": a["name"], "size": a["size"], "sha256": a["sha256"]}
            for a in assets
        ],
    }
    return json.dumps(ordered, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def cmd_keygen(_args):
    seed = os.urandom(32)
    pub = ed25519_public(seed)
    print(json.dumps({
        "algorithm": "ed25519",
        "public_key_hex": pub.hex(),
        "secret_key_hex": seed.hex(),
    }, indent=2))


def cmd_sign(args):
    try:
        seed = bytes.fromhex(args.key_hex.strip())
    except ValueError:
        raise SystemExit("私钥不是有效十六进制")
    if len(seed) != 32:
        raise SystemExit("私钥种子必须为 32 字节（64 位十六进制）")
    if not os.path.isdir(args.assets_dir):
        raise SystemExit(f"资产目录不存在：{args.assets_dir}")
    assets = []
    for name in sorted(os.listdir(args.assets_dir)):
        path = os.path.join(args.assets_dir, name)
        if not os.path.isfile(path):
            continue
        if name == "release.json" or name.startswith("."):
            continue
        assets.append({
            "name": name,
            "size": os.path.getsize(path),
            "sha256": sha256_file(path),
        })
    if not assets:
        raise SystemExit("资产目录为空，无法生成签名清单")
    release = {
        "schema": 1,
        "version": args.version.lstrip("vV"),
        "tag": args.tag,
        "assets": assets,
    }
    payload = canonical_payload(release)
    signature = ed25519_sign(seed, payload).hex()
    manifest = {
        "schema": release["schema"],
        "version": release["version"],
        "tag": release["tag"],
        "assets": release["assets"],
        "signature": signature,
    }
    out_dir = os.path.dirname(os.path.abspath(args.output))
    os.makedirs(out_dir, exist_ok=True)
    tmp = args.output + ".tmp"
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        json.dump(manifest, f, ensure_ascii=False, indent=2)
        f.write("\n")
    os.replace(tmp, args.output)
    print(f"已生成签名清单 {args.output}（{len(assets)} 个资产，版本 {release['version']}）")
    print(f"payload_sha256={hashlib.sha256(payload).hexdigest()}")


def main():
    _self_test()
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser("keygen")
    p_sign = sub.add_parser("sign")
    p_sign.add_argument("--key-hex", required=True)
    p_sign.add_argument("--version", required=True)
    p_sign.add_argument("--tag", required=True)
    p_sign.add_argument("--assets-dir", required=True)
    p_sign.add_argument("--output", required=True)
    args = parser.parse_args()
    if args.cmd == "keygen":
        cmd_keygen(args)
    else:
        cmd_sign(args)


if __name__ == "__main__":
    main()
