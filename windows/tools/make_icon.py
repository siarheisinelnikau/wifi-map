"""Rebuild the original floor-plan/radio identity without external packages."""
from pathlib import Path
import math
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1]

def png(size):
    def segment(u, v, ax, ay, bx, by):
        length = (bx-ax)**2 + (by-ay)**2
        t = min(1, max(0, ((u-ax)*(bx-ax) + (v-ay)*(by-ay)) / length))
        return math.hypot(u-(ax+t*(bx-ax)), v-(ay+t*(by-ay)))

    rows = []
    for y in range(size):
        row = bytearray()
        for x in range(size):
            colors = []
            for sy in range(4):
                for sx in range(4):
                    u, v = (x+(sx+.5)/4)/size, (y+(sy+.5)/4)/size
                    dx, dy = max(abs(u-.5)-.31, 0), max(abs(v-.5)-.31, 0)
                    if dx*dx+dy*dy > .16*.16:
                        colors.append((0,0,0,0)); continue
                    color = (18, 54, 64, 255)
                    # The same plan outline, arcs and origin used by Android.
                    plan = ((.24,.27,.43,.27), (.24,.27,.24,.75), (.24,.75,.73,.75), (.73,.75,.73,.66))
                    if any(segment(u, v, *edge) < .037 for edge in plan):
                        color = (240, 249, 246, 255)
                    angle = math.atan2(v-.595, u-.615)
                    r = math.hypot(u-.615, v-.595)
                    if -2.34 < angle < -.80 and any(abs(r-radius) < .036 for radius in (.16, .29)):
                        color = (130, 185, 206, 255)
                    if math.hypot(u-.615,v-.602) < .052:
                        color = (226, 185, 119, 255)
                    colors.append(color)
            covered = [c for c in colors if c[3]]
            if covered:
                row.extend([round(sum(c[i] for c in covered)/len(covered)) for i in range(3)])
                row.append(round(255*len(covered)/16))
            else:
                row.extend((0, 0, 0, 0))
        rows.append(b'\0'+row)
    def chunk(name, data):
        return struct.pack('>I',len(data))+name+data+struct.pack('>I',zlib.crc32(name+data)&0xffffffff)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',size,size,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(b''.join(rows),9))+chunk(b'IEND',b'')

sizes = [16,20,24,32,48,64,128,256]
images = [png(s) for s in sizes]
offset = 6+16*len(sizes)
entries = []
for size, data in zip(sizes, images):
    entries.append(struct.pack('<BBBBHHII',size%256,size%256,0,0,1,32,len(data),offset))
    offset += len(data)
(ROOT/'assets'/'wifi-map.ico').write_bytes(struct.pack('<HHH',0,1,len(sizes))+b''.join(entries)+b''.join(images))
(ROOT/'assets'/'icon.png').write_bytes(images[-1])
