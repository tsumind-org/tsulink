"""Kiểm độc lập vector thay khoá (LOCAL_SYNC.md "Thay khoá thiết bị", tsulink ADR-0010 sửa đổi 1) - conformance/rotation-vector-1.json.

Cài đặt thứ hai, viết lại từ chuẩn bằng Python thuần (không thư viện ngoài): bộ đọc DER, tách SPKI và phần mở rộng
TsuLinkRotation, kiểm tự ký của chứng thư thay khoá và chữ ký ECDSA P-256/SHA-256 từng bước (định dạng LOCAL_SYNC.md v1.2.0). Đây là công cụ kiểm chéo, KHÔNG phải mã sản phẩm (không hằng
thời gian). Mã thoát 0 = ca hợp lệ nhận đúng gốc và mọi ca sai bị từ chối.
"""
import hashlib
import json
import pathlib
import sys

OID = bytes.fromhex("69819dc891d980c6b29d89b0f1e29da1e3b7e721")
P256_ALG = bytes.fromhex("06072a8648ce3d020106082a8648ce3d030107")
ECDSA_SHA256 = bytes.fromhex("300a06082a8648ce3d040302")  # AlgorithmIdentifier đầy đủ
MAX_EXT, MAX_ROT_CERT, MAX_CHAIN, FUTURE = 8 * 1024, 10 * 1024, 4, 24 * 3600

# Đường cong P-256 (FIPS 186-4 D.1.2.3).
P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
A = P - 3
B = 0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B
G = (0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
     0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5)


def add(p1, p2):
    if p1 is None:
        return p2
    if p2 is None:
        return p1
    (x1, y1), (x2, y2) = p1, p2
    if x1 == x2 and (y1 + y2) % P == 0:
        return None
    if p1 == p2:
        lam = (3 * x1 * x1 + A) * pow(2 * y1, -1, P) % P
    else:
        lam = (y2 - y1) * pow(x2 - x1, -1, P) % P
    x3 = (lam * lam - x1 - x2) % P
    return x3, (lam * (x1 - x3) - y1) % P


def mul(k, pt):
    r = None
    while k:
        if k & 1:
            r = add(r, pt)
        pt = add(pt, pt)
        k >>= 1
    return r


def tlv(b, i=0):
    """(thẻ, nội dung, vị trí kế) - DER chặt."""
    tag, first = b[i], b[i + 1]
    if tag & 0x1F == 0x1F:
        raise ValueError("thẻ nhiều byte")
    if first < 0x80:
        n, hdr = first, 2
    else:
        k = first & 0x7F
        if not 1 <= k <= 4 or b[i + 2] == 0:
            raise ValueError("độ dài")
        n, hdr = int.from_bytes(b[i + 2:i + 2 + k], "big"), 2 + k
        if n < 0x80:
            raise ValueError("độ dài không tối thiểu")
    end = i + hdr + n
    if end > len(b):
        raise ValueError("thiếu byte")
    return tag, b[i + hdr:end], end


def parse_cert(der):
    t, cert, end = tlv(der)
    if t != 0x30 or end != len(der):
        raise ValueError("chứng thư")
    _, tbs, i = tlv(cert)
    tbs_full = cert[:i]
    t, _, j = tlv(cert, i)
    sig_alg = cert[i:j]
    t2, sig_bits, j = tlv(cert, j)
    if t != 0x30 or t2 != 0x03 or j != len(cert) or not sig_bits or sig_bits[0] != 0:
        raise ValueError("chữ ký chứng thư")
    i, items = 0, []
    while i < len(tbs):
        start = i
        t, c, i = tlv(tbs, i)
        items.append((t, c, tbs[start:i]))
    if items[0][0] == 0xA0:
        items = items[1:]
    spki_t, spki_c, spki = items[5]
    if spki_t != 0x30:
        raise ValueError("SPKI")
    _, alg, j = tlv(spki_c)
    _, bits, _ = tlv(spki_c, j)
    rotation = None
    for t, c, _ in items[6:]:
        if t != 0xA3:
            continue
        _, lst, _ = tlv(c)
        k = 0
        while k < len(lst):
            _, ext, k = tlv(lst, k)
            _, oid, m = tlv(ext)
            t2, v, m = tlv(ext, m)
            if t2 == 0x01:
                if oid == OID:
                    raise ValueError("tới hạn")
                t2, v, m = tlv(ext, m)
            if oid == OID:
                if rotation is not None:
                    raise ValueError("lặp")
                rotation = v
    if bits[0] != 0:
        raise ValueError("bit thừa")
    return {"spki": spki, "alg": alg, "key": bits[1:], "rotation": rotation,
            "tbs": tbs_full, "sig_alg": sig_alg, "sig": sig_bits[1:]}


def uint(c):
    if not c or c[0] & 0x80 or (len(c) > 1 and c[0] == 0 and not c[1] & 0x80):
        raise ValueError("số nguyên")
    v = int.from_bytes(c, "big")
    if v >= 2**63:
        raise ValueError("số nguyên lớn")
    return v


def parse_rotation(ext):
    if len(ext) > MAX_EXT:
        raise ValueError("quá 8 KiB")
    _, body, end = tlv(ext)
    if end != len(ext):
        raise ValueError("thừa byte")
    _, v, i = tlv(body)
    _, alg, i = tlv(body, i)
    _, chain, i = tlv(body, i)
    if uint(v) != 1 or alg != b"ecdsa-p256-sha256" or i != len(body):
        raise ValueError("phiên bản/thuật toán")
    steps, k = [], 0
    while k < len(chain):
        _, st, k = tlv(chain, k)
        _, cert, m = tlv(st)
        _, at, m = tlv(st, m)
        _, sig, m = tlv(st, m)
        steps.append((cert, uint(at), sig))
    if not 1 <= len(steps) <= MAX_CHAIN:
        raise ValueError("số bước")
    return steps


def ecdsa_ok(key, msg, sig):
    if len(key) != 65 or key[0] != 4:
        return False
    q = (int.from_bytes(key[1:33], "big"), int.from_bytes(key[33:], "big"))
    if (q[1] ** 2 - q[0] ** 3 - A * q[0] - B) % P:
        return False
    _, rs, end = tlv(sig)
    if end != len(sig):
        return False
    _, r, i = tlv(rs)
    _, s, i = tlv(rs, i)
    r, s = int.from_bytes(r, "big"), int.from_bytes(s, "big")
    if not (0 < r < N and 0 < s < N):
        return False
    e = int.from_bytes(hashlib.sha256(msg).digest(), "big")
    w = pow(s, -1, N)
    pt = add(mul(e * w % N, G), mul(r * w % N, q))
    return pt is not None and pt[0] % N == r


def fp(der):
    return hashlib.sha256(der).hexdigest().upper()


def verify(ee, rot, pinned, now):
    try:
        if fp(ee) in pinned:
            return None  # đã ghim: không xét lời thay khoá (bên kiểm thật nhận luôn, không phân tích chứng thư thứ hai)
        if len(rot) > MAX_ROT_CERT:
            return None  # quá 10 KiB: từ chối trước khi phân tích
        e, c = parse_cert(ee), parse_cert(rot)
        if e["alg"] != P256_ALG or e["rotation"] is not None or c["spki"] != e["spki"]:
            return None
        if c["sig_alg"] != ECDSA_SHA256 or not ecdsa_ok(c["key"], c["tbs"], c["sig"]):
            return None  # chứng thư thay khoá phải tự ký đúng
        steps = parse_rotation(c["rotation"])
        fps = [fp(s[0]) for s in steps]
        roots = [i for i, f in enumerate(fps) if f in pinned]
        if len(roots) != 1:
            return None
        k = roots[0]
        if fp(ee) in fps[k:] or len(set(fps[k:])) != len(fps[k:]):
            return None
        infos = [parse_cert(s[0]) for s in steps[k:]]
        last = None
        for j, ((cert, at, sig), info) in enumerate(zip(steps[k:], infos)):
            if (last is not None and at <= last) or at > now + FUTURE or info["alg"] != P256_ALG \
                    or info["rotation"] is not None:  # bước nhúng chứng thư đầu cuối TRƠN cũ
                return None
            last = at
            nxt = infos[j + 1]["spki"] if j + 1 < len(infos) else e["spki"]
            msg = b"tsulink-rotate/1" + hashlib.sha256(cert).digest() + hashlib.sha256(nxt).digest() + at.to_bytes(8, "big")
            if not ecdsa_ok(info["key"], msg, sig):
                return None
        return fps[k]
    except (ValueError, IndexError):
        return None


def main():
    v = json.loads((pathlib.Path(__file__).parent / "rotation-vector-1.json").read_text())
    pinned, now, ok = {v["pinned"]}, v["now"], True
    good = v["valid"]
    ee, rot = bytes.fromhex(good["end_entity"]), bytes.fromhex(good["rotation_cert"])
    got = verify(ee, rot, pinned, now)
    print(f"hợp lệ: gốc={got} mong đợi={good['expect_root']}")
    ok &= got == good["expect_root"] and fp(ee) == good["fingerprint"]
    for bad in v["invalid"]:
        got = verify(bytes.fromhex(bad["end_entity"]), bytes.fromhex(bad["rotation_cert"]), pinned, now)
        print(f"sai {bad['name']}: {'từ chối' if got is None else 'NHẬN NHẦM'}")
        ok &= got is None
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
