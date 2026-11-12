"""Pack a release niuma.exe into a small stub that restores the full program on its first run.

    python tools/pack.py <niuma.exe> <output.exe>
    python tools/pack.py --fixture    rewrites bootstrap/tests/*.bin, which the stub's tests unpack

Builds bootstrap/, then appends the compressed program to it. The stub restores the program and swaps
itself out (bootstrap/src/unpack.rs, which must mirror encode_code and the layout written here).

Code gets its own streams because moving call, jump and RIP-relative operands out as absolute
addresses saves about 10% over LZMA's BCJ filter. The icon is in the stub already, so the program's
copy is left out and copied back from the stub.
"""
import lzma
import random
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BOOTSTRAP = ROOT / "bootstrap"
MAGIC = b"NMPACK01"
ADDRESS_LIMIT = 2 << 20  # Operands pointing further than this are not addresses inside the image, which is under 1 MB.
CALL, JUMP, INDIRECT, DATA = range(4)
DATA_OPCODES = frozenset(
    [0x8B, 0x8D, 0x89, 0x3B, 0x39, 0x03, 0x2B, 0x0B, 0x33, 0x85, 0x83, 0x80, 0x81, 0xC7, 0xC6, 0x88, 0x8A, 0x63, 0x13, 0x1B, 0x23]
)
SSE_OPCODES = frozenset(
    [0x10, 0x11, 0x28, 0x29, 0x6F, 0x7F, 0x2E, 0x2F, 0x54, 0x57, 0x58, 0x59, 0xB6, 0xB7, 0xBE, 0xBF, 0x1F, 0xAF]
)


def encode_code(text):
    size = len(text)
    code = bytearray()
    addresses = [bytearray() for _ in range(4)]
    flags = [bytearray() for _ in range(4)]
    i = 0
    while i < size:
        byte = text[i]
        code.append(byte)
        i += 1
        stream = None
        if byte == 0xE8:
            stream = CALL
        elif byte == 0xE9:
            stream = JUMP
        elif byte == 0x0F and i < size:
            next_byte = text[i]
            if 0x80 <= next_byte <= 0x8F:
                code.append(next_byte)
                i += 1
                stream = JUMP
            elif next_byte in SSE_OPCODES and i + 1 < size and text[i + 1] & 0xC7 == 5:
                code += text[i:i + 2]
                i += 2
                stream = DATA
        elif byte == 0xFF and i < size and text[i] in (0x15, 0x25):
            code.append(text[i])
            i += 1
            stream = INDIRECT
        elif byte in DATA_OPCODES and i < size and text[i] & 0xC7 == 5:
            code.append(text[i])
            i += 1
            stream = DATA
        if stream is not None and i + 4 <= size:
            target = (int.from_bytes(text[i:i + 4], "little") + i + 4) & 0xFFFFFFFF
            if target < ADDRESS_LIMIT:
                flags[stream].append(1)
                addresses[stream] += target.to_bytes(4, "big")
                i += 4
            else:
                flags[stream].append(0)
    return code, addresses, flags


def decode_code(code, addresses, flags, size):
    out = bytearray()
    used = [0] * 4
    flagged = [0] * 4
    at = 0
    while at < len(code):
        byte = code[at]
        out.append(byte)
        at += 1
        stream = None
        if byte == 0xE8:
            stream = CALL
        elif byte == 0xE9:
            stream = JUMP
        elif byte == 0x0F and at < len(code):
            if 0x80 <= code[at] <= 0x8F:
                out.append(code[at])
                at += 1
                stream = JUMP
            elif code[at] in SSE_OPCODES and at + 1 < len(code) and code[at + 1] & 0xC7 == 5:
                out += code[at:at + 2]
                at += 2
                stream = DATA
        elif byte == 0xFF and at < len(code) and code[at] in (0x15, 0x25):
            out.append(code[at])
            at += 1
            stream = INDIRECT
        elif byte in DATA_OPCODES and at < len(code) and code[at] & 0xC7 == 5:
            out.append(code[at])
            at += 1
            stream = DATA
        if stream is not None and len(out) + 4 <= size:
            flag = flags[stream][flagged[stream]]
            flagged[stream] += 1
            if flag == 1:
                target = int.from_bytes(addresses[stream][used[stream]:used[stream] + 4], "big")
                used[stream] += 4
                out += ((target - len(out) - 4) & 0xFFFFFFFF).to_bytes(4, "little")
    return bytes(out)


def lzma_stream(data, lc, lp, pb):
    """One stream as the stub reads it: the properties byte, then raw LZMA."""
    options = {
        "id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "dict_size": 64 << 20,
        "lc": lc, "lp": lp, "pb": pb, "nice_len": 273, "mf": lzma.MF_BT4, "depth": 1000,
    }
    return bytes([(pb * 5 + lp) * 9 + lc]) + lzma.compress(bytes(data), format=lzma.FORMAT_RAW, filters=[options])


def smallest(data, *properties):
    return min((lzma_stream(data, *each) for each in properties), key=len)


def fnv1a(data):
    value = 0xCBF29CE484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def sections(exe):
    """Name, file offset and file size of every section."""
    header = struct.unpack_from("<I", exe, 0x3C)[0]
    count = struct.unpack_from("<H", exe, header + 6)[0]
    optional = struct.unpack_from("<H", exe, header + 20)[0]
    for index in range(count):
        entry = header + 24 + optional + index * 40
        size, start = struct.unpack_from("<II", exe, entry + 16)
        yield exe[entry:entry + 8].rstrip(b"\0").decode(), start, size


def icon_images(icon):
    count = struct.unpack_from("<H", icon, 4)[0]
    for index in range(count):
        size, start = struct.unpack_from("<II", icon, 6 + 16 * index + 8)
        yield icon[start:start + size]


def pack(program, code_start, code_size, cuts, stub, shared):
    """`stub` and then `program`, in the layout bootstrap/src/unpack.rs describes.

    `cuts` are offsets where the part outside the code starts a new stream. `shared` are byte strings
    that the stub may hold as well; the program's copies of those are restored from the stub's.
    """
    plain = bytearray(program)
    patches = []
    for blob in shared:
        to, source = program.find(blob), stub.find(blob)
        if source >= 0 and to >= 0 and (to + len(blob) <= code_start or to >= code_start + code_size):
            plain[to:to + len(blob)] = bytes(len(blob))
            patches.append((to, source, len(blob)))

    text = bytes(plain[code_start:code_start + code_size])
    code, addresses, flags = encode_code(text)
    if decode_code(code, addresses, flags, code_size) != text:
        raise SystemExit("code filter does not round-trip")
    streams = [(smallest(code, (3, 0, 0), (4, 0, 0)), len(code))]
    streams += [(smallest(a, (0, 0, 0), (0, 2, 2)), len(a)) for a in addresses]
    streams += [(lzma_stream(f, 0, 0, 0), len(f)) for f in flags]
    rest = plain[:code_start] + plain[code_start + code_size:]
    cuts = {cut if cut <= code_start else cut - code_size for cut in cuts if not code_start < cut < code_start + code_size}
    edges = sorted({0, len(rest), *cuts})
    choices = [(lc, lp, pb) for lc, lp in ((3, 0), (0, 0), (0, 2), (2, 2), (4, 0)) for pb in (0, 2)]
    for start, end in zip(edges, edges[1:]):
        streams.append((smallest(rest[start:end], *choices), end - start))

    footer = b"".join(struct.pack("<3I", *patch) for patch in patches)
    footer += struct.pack("<4IQ", code_start, code_size, len(program), len(patches), fnv1a(program))
    footer += struct.pack(f"<{2 * len(streams) + 1}I", *(len(s) for s, _ in streams), *(n for _, n in streams), len(streams))
    return stub + b"".join(s for s, _ in streams) + footer + MAGIC, [len(s) for s, _ in streams]


def build_stub():
    target = ROOT / "target" / "bootstrap"
    # Without the C runtime. The flag is here and not in build.rs because the stub's tests need the runtime.
    command = ["cargo", "rustc", "--release", "--locked", "--target-dir", str(target), "--", "-C", "link-arg=/NODEFAULTLIB"]
    subprocess.run(command, cwd=BOOTSTRAP, check=True)
    return (target / "release" / "niuma-bootstrap.exe").read_bytes()


def fixture():
    """A small stand-in for a program: code with every kind of operand the filter moves, data that repeats, a shared part."""
    dice = random.Random(1)
    noise = lambda length: bytes(dice.randrange(256) for _ in range(length))
    shared = noise(300)
    code = bytearray()
    while len(code) < 3000:
        opcode = dice.choice([b"\xE8", b"\xE9", b"\x0F\x84", b"\xFF\x15", b"\x48\x8D\x05", b"\x0F\x10\x05", b"\x90", noise(3)])
        operand = dice.choice([dice.randrange(6000), dice.randrange(1 << 32)]) - len(code) - len(opcode) - 4
        code += opcode + (operand & 0xFFFFFFFF).to_bytes(4, "little")
    header = b"MZ" + noise(200)
    data = b"".join(dice.choice([b"niuma", b"\0\0\0\0", noise(5)]) for _ in range(600)) + shared + noise(50)
    program = header + code + data
    packed, _ = pack(program, len(header), len(code), [len(header) + len(code) + 1000], noise(100) + shared + noise(20), [shared])
    (BOOTSTRAP / "tests" / "plain.bin").write_bytes(program)
    (BOOTSTRAP / "tests" / "packed.bin").write_bytes(packed)


def main():
    if sys.argv[1:] == ["--fixture"]:
        return fixture()
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    program = Path(sys.argv[1]).read_bytes()
    parts = list(sections(program))
    code_start, code_size = next((start, size) for name, start, size in parts if name == ".text")
    stub = build_stub()
    shared = list(icon_images((ROOT / "niuma" / "assets" / "app.ico").read_bytes()))
    packed, sizes = pack(program, code_start, code_size, [start for _, start, _ in parts], stub, shared)
    Path(sys.argv[2]).write_bytes(packed)
    print(f"stub {len(stub)}  code {sum(sizes[:9])}  other {sum(sizes[9:])}")
    print(f"{len(program)} -> {len(packed)} bytes ({len(packed) / len(program):.1%})")


if __name__ == "__main__":
    main()
