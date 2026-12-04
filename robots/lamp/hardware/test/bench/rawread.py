import os, select, termios, time
fd=os.open("/dev/ttyACM0",os.O_RDWR|os.O_NOCTTY); t=termios.tcgetattr(fd); t[0]=0;t[1]=0;t[2]=termios.CS8|termios.CREAD|termios.CLOCAL;t[3]=0;t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd,termios.TCSANOW,t)
def rd(i,a,n):
    p=[0xFF,0xFF,i,4,2,a,n]; p.append((~sum(p[2:]))&0xFF); termios.tcflush(fd,termios.TCIOFLUSH); os.write(fd,bytes(p)); b=b""; e=time.time()+0.05
    while len(b)<6+n and time.time()<e:
        if select.select([fd],[],[],0.01)[0]: b+=os.read(fd,64)
    return b
odd=0; N=0
for r in range(60):
    for i in range(1,6):
        b=rd(i,56,8); N+=1; k=b.find(b"\xff\xff"); f=b[k:k+14] if k>=0 else b""
        ok=len(f)==14 and f[2]==i and ((~sum(f[2:-1]))&0xFF)==f[-1]
        if not ok or f[12]>60 or f[11]<100:
            odd+=1
            if odd<=12: print(f"servo {i}: raw {b.hex(' ')} ok={ok}")
print(f"{N} reads, {odd} odd")
