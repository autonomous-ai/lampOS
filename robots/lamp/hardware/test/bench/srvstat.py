# srvstat.py — read-only: position, load, volt, temp, status for servos 1-5
import os, select, termios, time
fd=os.open("/dev/ttyACM0",os.O_RDWR|os.O_NOCTTY); t=termios.tcgetattr(fd); t[0]=0;t[1]=0;t[2]=termios.CS8|termios.CREAD|termios.CLOCAL;t[3]=0;t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd,termios.TCSANOW,t)
def rd(i,a,n):
    p=[0xFF,0xFF,i,4,2,a,n]; p.append((~sum(p[2:]))&0xFF); termios.tcflush(fd,termios.TCIOFLUSH); os.write(fd,bytes(p)); b=b""; e=time.time()+0.1
    while len(b)<6+n and time.time()<e:
        if select.select([fd],[],[],0.02)[0]: b+=os.read(fd,64)
    k=b.find(b"\xff\xff")
    if k<0 or len(b)<k+6+n: return None
    f=b[k:k+6+n]
    return list(f[5:5+n]) if ((~sum(f[2:-1]))&0xFF)==f[-1] else None
for i in range(1,6):
    r=rd(i,56,8); tq=rd(i,40,1)
    if not r: print(f"servo {i}: no answer"); continue
    pos=r[0]|r[1]<<8; ld=r[4]|r[5]<<8; ld=(ld&0x3ff)/10*(-1 if ld&0x400 else 1)
    print(f"servo {i}: pos {pos} load {ld:+.1f}% {r[6]/10:.1f}V {r[7]}C torque {tq[0] if tq else '?'}")
