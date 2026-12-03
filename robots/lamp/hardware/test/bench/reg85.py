import os, sys, termios, time
fd = os.open("/dev/ttyACM0", os.O_RDWR | os.O_NOCTTY)
a = termios.tcgetattr(fd); a[0]=a[1]=a[3]=0; a[2]=termios.CS8|termios.CREAD|termios.CLOCAL
a[4]=a[5]=termios.B1000000; a[6][termios.VMIN]=0; a[6][termios.VTIME]=1; termios.tcsetattr(fd, termios.TCSANOW, a)
def pkt(i, ins, p):
    b=[i, len(p)+2, ins]+p; return bytes([0xFF,0xFF]+b+[(~sum(b))&0xFF])
def tx(i, ins, p, n):
    termios.tcflush(fd, termios.TCIOFLUSH); os.write(fd, pkt(i, ins, p)); time.sleep(0.01)
    r=b""; t=time.time()
    while len(r) < 6+n and time.time()-t < 0.2: r += os.read(fd, 64)
    k=r.find(b"\xff\xff"); return r[k+5:k+5+n] if k>=0 else None
def rd(i, addr): v=tx(i, 2, [addr, 1], 1); return v[0] if v else None
def wr(i, addr, v): return tx(i, 3, [addr, v], 0)
if len(sys.argv) > 1:
    i=int(sys.argv[1]); wr(i,55,0); time.sleep(0.02); wr(i,85,254); time.sleep(0.02); wr(i,55,1); time.sleep(0.05)
for i in range(1,6): print(f"servo {i}: reg41={rd(i,41)} reg85={rd(i,85)}")
