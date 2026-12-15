import os, select, termios, time
fd = os.open("/dev/ttyACM0", os.O_RDWR | os.O_NOCTTY)
t = termios.tcgetattr(fd); t[0]=0; t[1]=0; t[2]=termios.CS8|termios.CREAD|termios.CLOCAL; t[3]=0
t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd, termios.TCSANOW, t)
def tx(sid, ins, params):
    p=[0xFF,0xFF,sid,len(params)+2,ins]+params; p.append((~sum(p[2:]))&0xFF)
    termios.tcflush(fd, termios.TCIOFLUSH); os.write(fd, bytes(p))
def rx(sid, n):
    b=b""; e=time.time()+0.05
    while len(b)<6+n and time.time()<e:
        if select.select([fd],[],[],0.01)[0]: b+=os.read(fd,64)
    k=b.find(b"\xff\xff")
    if k<0 or len(b)<k+6+n: return None
    f=b[k:k+6+n]
    if f[2]!=sid or f[3]!=n+2 or ((~sum(f[2:-1]))&0xFF)!=f[-1]: return None
    return f[5:5+n]
def read(sid, a, n):
    for _ in range(3):
        tx(sid,2,[a,n]); d=rx(sid,n)
        if d is not None: return d
for s in range(1,6):
    out=[]
    for _ in range(5):
        d=read(s,56,6)
        out.append((d[0]|d[1]<<8, ((d[4]|d[5]<<8)&0x3FF), "ccw" if (d[5]&4) else "cw") if d else None); time.sleep(0.1)
    g=read(s,42,2); print("servo", s, "goal", (g[0]|g[1]<<8) if g else None, "pos/load:", out)
