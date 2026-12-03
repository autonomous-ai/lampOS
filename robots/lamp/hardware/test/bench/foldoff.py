# foldoff.py — fold the arm slowly to lamp.env's folded pose, wait, then torque off all five
import os, re, termios, time
env = open("/etc/lampOS/body/lamp.env").read()
arg = lambda n: [int(x) for x in re.search(r"--%s ([0-9,]+)" % n, env).group(1).split(",")]
home, folded = arg("home"), arg("folded-arm")
FOLD = {1: home[2], 2: folded[0], 3: folded[1], 4: home[1], 5: home[0]}
fd=os.open("/dev/ttyACM0",os.O_RDWR|os.O_NOCTTY); t=termios.tcgetattr(fd); t[0]=0;t[1]=0;t[2]=termios.CS8|termios.CREAD|termios.CLOCAL;t[3]=0;t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd,termios.TCSANOW,t)
def w(i, a, d):
    p=[0xFF,0xFF,i,len(d)+3,3,a]+d; p.append((~sum(p[2:]))&0xFF); termios.tcflush(fd,termios.TCIOFLUSH); os.write(fd,bytes(p)); time.sleep(0.02)
for i, g in FOLD.items():
    w(i, 41, [20]); w(i, 42, [g & 0xFF, g >> 8, 0, 0, 300 & 0xFF, 300 >> 8])
time.sleep(6)
for i in range(1, 6): w(i, 40, [0])
print("folded to", FOLD, "and torque off")
