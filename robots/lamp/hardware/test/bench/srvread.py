import os, select, termios, time
fd=os.open("/dev/ttyACM0",os.O_RDWR|os.O_NOCTTY); t=termios.tcgetattr(fd); t[0]=0;t[1]=0;t[2]=termios.CS8|termios.CREAD|termios.CLOCAL;t[3]=0;t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd,termios.TCSANOW,t)
def x(i,a,n):
    p=[0xFF,0xFF,i,4,2,a,n]; p.append((~sum(p[2:]))&0xFF); termios.tcflush(fd,termios.TCIOFLUSH); os.write(fd,bytes(p)); b=b""; e=time.time()+0.1
    while len(b)<6+n and time.time()<e:
        if select.select([fd],[],[],0.02)[0]: b+=os.read(fd,64)
    k=b.find(b"\xff\xff")
    if k<0 or len(b)<k+6+n: return None
    d=b[k+5:k+5+n]; return d[0]|(d[1]<<8) if n==2 else d[0]
for i in range(1,6):
    o=x(i,31,2); o=None if o is None else (-(o&0x7ff) if o&0x800 else o)
    print(f"servo {i}: pos {x(i,56,2)} offset {o} limits {x(i,9,2)}-{x(i,11,2)}")
