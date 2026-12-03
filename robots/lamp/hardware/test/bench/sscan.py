import os, termios, time
fd = os.open("/dev/ttyACM0", os.O_RDWR | os.O_NOCTTY)
def setb(b):
    a = termios.tcgetattr(fd); a[0]=a[1]=a[3]=0; a[2]=termios.CS8|termios.CREAD|termios.CLOCAL
    a[4]=a[5]=b; a[6][termios.VMIN]=0; a[6][termios.VTIME]=0; termios.tcsetattr(fd, termios.TCSANOW, a)
def ping(i):
    b=[i,2,1]; p=bytes([0xFF,0xFF]+b+[(~sum(b))&0xFF])
    termios.tcflush(fd, termios.TCIOFLUSH); os.write(fd,p); time.sleep(0.004)
    r=b""; t=time.time()
    while time.time()-t<0.02:
        try: r+=os.read(fd,64)
        except BlockingIOError: pass
    return b"\xff\xff"+bytes([i]) in r
for name,b in (("1M",termios.B1000000),("500k",termios.B500000),("115200",termios.B115200)):
    setb(b); found=[i for i in range(0,254) if ping(i)]
    print(f"{name}: {found if found else 'none'}")
