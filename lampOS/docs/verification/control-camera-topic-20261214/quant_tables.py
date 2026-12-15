"""The quantisation tables' estimated libjpeg quality per frame size: headers only."""
import os, struct, sys, collections
STD_L=[16,11,10,16,24,40,51,61,12,12,14,19,26,58,60,55,14,13,16,24,40,57,69,56,14,17,22,29,51,87,80,62,18,22,37,56,68,109,103,77,24,35,55,64,81,104,113,92,49,64,78,87,103,121,120,101,72,92,95,98,112,100,103,99]
ZZ=[0,1,8,16,9,2,3,10,17,24,32,25,18,11,4,5,12,19,26,33,40,48,41,34,27,20,13,6,7,14,21,28,35,42,49,56,57,50,43,36,29,22,15,23,30,37,44,51,58,59,52,45,38,31,39,46,53,60,61,54,47,55,62,63]
def quality(t):
    nat=[0]*64
    for i,v in enumerate(t): nat[ZZ[i]]=v
    s=sum(nat)/sum(STD_L)*100
    return round(100-s/2) if s<=100 else round(5000/s)
def parse(head):
    at=2; size=None; qs={}
    while at+4<=len(head):
        if head[at]!=0xff: break
        m=head[at+1]; ln=struct.unpack('>H',head[at+2:at+4])[0]; seg=head[at+4:at+2+ln]
        if m==0xdb:
            i=0
            while i<len(seg):
                pq=seg[i]>>4; tq=seg[i]&15; i+=1
                n=128 if pq else 64
                vals=list(seg[i:i+n]) if not pq else [struct.unpack('>H',seg[i+2*k:i+2*k+2])[0] for k in range(64)]
                qs[tq]=quality(vals); i+=n
        if 0xc0<=m<=0xcf and m not in (0xc4,0xc8,0xcc):
            h,w=struct.unpack('>HH',seg[1:5]); size=(w,h)
        if m==0xda: break
        at+=2+ln
    return size, tuple(sorted(qs.items()))
def frames(path):
    if os.path.isdir(path):
        for n in sorted(os.listdir(path)):
            if n.endswith('.jpg'):
                with open(os.path.join(path,n),'rb') as f: yield f.read(4096)
    else:
        with open(path,'rb') as f:
            while True:
                h=f.read(12)
                if len(h)<12: break
                _,L=struct.unpack('<QI',h); b=f.read(L)
                if len(b)<L: break
                yield b[:4096]
for path in sys.argv[1:]:
    c=collections.Counter(parse(h) for h in frames(path))
    print(path.split('/data/')[-1], c.most_common(6))
