exec(open("/tmp/rr.py").read().split("torque = ")[0])
for s in range(1,6):
    o=read(s,31,2); l=read(s,9,4); p=read(s,56,2); a=read(s,85,1)
    off=(o[0]|o[1]<<8) if o else None
    if off is not None and off & 0x800: off=-(off&0x7FF)
    print(f"servo {s}: offset {off} limits {(l[0]|l[1]<<8, l[2]|l[3]<<8) if l else None} pos {(p[0]|p[1]<<8) if p else None} reg85 {a[0] if a else None}")
