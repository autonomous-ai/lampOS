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
torque = {s: read(s,40,1) for s in range(1,6)}
print("torque before:", {s:(v[0] if v else None) for s,v in torque.items()})
for s in range(1,6): tx(s,3,[40,0]); rx(s,0)
time.sleep(2)
for s in range(1,6):
    vals=[read(s,62,2) for _ in range(5)]
    print("servo", s, "volt/temp x5:", [(v[0]/10, v[1]) if v else None for v in vals])
