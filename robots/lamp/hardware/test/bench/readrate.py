# readrate.py — read-only bus check: read position of servos 1-5, N rounds, count misses per servo
import os, select, termios, time, sys
N=int(sys.argv[1]) if len(sys.argv)>1 else 1000
fd=os.open("/dev/ttyACM0",os.O_RDWR|os.O_NOCTTY); t=termios.tcgetattr(fd); t[0]=0;t[1]=0;t[2]=termios.CS8|termios.CREAD|termios.CLOCAL;t[3]=0;t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd,termios.TCSANOW,t)
def rd(i,a,n,to):
    p=[0xFF,0xFF,i,4,2,a,n]; p.append((~sum(p[2:]))&0xFF); termios.tcflush(fd,termios.TCIOFLUSH); os.write(fd,bytes(p)); b=b""; e=time.time()+to
    while len(b)<6+n and time.time()<e:
        if select.select([fd],[],[],0.005)[0]: b+=os.read(fd,64)
    k=b.find(b"\xff\xff")
    return k>=0 and len(b)>=k+6+n and ((~sum(b[k+2:k+5+n]))&0xFF)==b[k+5+n]
miss={i:0 for i in range(1,6)}; slow={i:0 for i in range(1,6)}
t0=time.time()
for r in range(N):
    for i in range(1,6):
        if not rd(i,56,2,0.05):
            miss[i]+=1
            if rd(i,56,2,0.2): slow[i]+=1
print(f"{N} rounds in {time.time()-t0:.0f}s; missed at 50 ms: {miss}; of those answered within 200 ms: {slow}")
