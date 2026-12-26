import sys, wave, math, struct
TONES = [31, 62, 125, 250, 500, 1000, 4000, 16000]
RATE = 48000
def make(path):
    with wave.open(path, 'wb') as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(RATE)
        out = bytearray()
        for f in TONES:
            for n in range(RATE):
                v = int(3277 * math.sin(2 * math.pi * f * n / RATE)); out += struct.pack('<hh', v, v)
        w.writeframes(bytes(out))
def read(path):
    raw = open(path, 'rb').read(); at = 12; fmt = None
    while at < len(raw):
        name, size = raw[at:at+4], struct.unpack('<I', raw[at+4:at+8])[0]
        if name == b'fmt ': fmt = struct.unpack('<HHIIHH', raw[at+8:at+24])
        if name == b'data': data = raw[at+8:at+8+size]
        at += 8 + size + (size & 1)
    bits, ch = fmt[5], fmt[1]
    if fmt[0] == 1 or bits == 16: vals = [v / 32768 for v in struct.unpack('<%dh' % (len(data)//2), data)]
    else: vals = struct.unpack('<%df' % (len(data)//4), data)
    return vals[::ch]
def levels(path):
    left = read(path); out = []
    for i in range(len(TONES)):
        part = left[i*RATE + RATE//3:(i+1)*RATE - RATE//6]
        out.append(20 * math.log10(max(1e-9, math.sqrt(2 * sum(v*v for v in part) / len(part)))))
    return out
if sys.argv[1] == 'make': make(sys.argv[2])
else:
    a, b = levels(sys.argv[2]), levels(sys.argv[3])
    print('  '.join('%d Hz %+.1f' % (f, y - x) for f, x, y in zip(TONES, a, b)))
