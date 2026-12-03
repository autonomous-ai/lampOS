import os, select, termios, time
fd=os.open("/dev/ttyACM0",os.O_RDWR|os.O_NOCTTY); t=termios.tcgetattr(fd); t[0]=0;t[1]=0;t[2]=termios.CS8|termios.CREAD|termios.CLOCAL;t[3]=0;t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd,termios.TCSANOW,t)
def rd(i,a,n):
    p=[0xFF,0xFF,i,4,2,a,n]; p.append((~sum(p[2:]))&0xFF); termios.tcflush(fd,termios.TCIOFLUSH); os.write(fd,bytes(p)); b=b""; e=time.time()+0.1
    while len(b)<6+n and time.time()<e:
        if select.select([fd],[],[],0.02)[0]: b+=os.read(fd,64)
    k=b.find(b"\xff\xff")
    if k<0 or len(b)<k+6+n: return "none"
    f=b[k:k+6+n]; ok=((~sum(f[2:-1]))&0xFF)==f[-1]
    return f"id{f[2]} err{f[4]:#x} {'ok' if ok else 'BADSUM'} " + " ".join(str(x) for x in f[5:5+n])
for r in range(3):
    for i in range(1,6): print(f"servo {i}: volt,temp = {rd(i,62,2)}")
    time.sleep(0.5)
