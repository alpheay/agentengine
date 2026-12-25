# Pictures with alpha for the marks on the cells: a frame, a frame with stripes, corners, a ring, a dot, four ticks. They are
# white, to take any colour, and have a dark edge, so that they are seen on bright grass and on grey stone too.
# python3 marks.py ../game/assets/textures/mark
import zlib, struct, math, sys
N=128
def byte(v): return max(0,min(255,int(v*255)))
def png(path, f, dark=lambda x,y:0.):
    # `dark` is how much there is of a dark edge, below what `f` draws.
    def pixel(x,y):
        a,d=min(1.,f(x,y)),min(1.,dark(x,y)); all=a+d*(1-a)
        return bytes((byte(a/all if all else 1.),)*3+(byte(all),))
    rows=b''
    for y in range(N):
        rows+=b'\0'+b''.join(pixel((x+.5)/N*2-1,(y+.5)/N*2-1) for x in range(N))
    def chunk(t,d): c=t+d; return struct.pack('>I',len(d))+c+struct.pack('>I',zlib.crc32(c))
    open(path,'wb').write(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',N,N,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(rows,9))+chunk(b'IEND',b''))
def box(x,y,half,r):
    qx,qy=abs(x)-half+r,abs(y)-half+r
    return math.hypot(max(qx,0),max(qy,0))+min(max(qx,qy),0)-r
def soft(d,w=0.02): return max(0.,min(1.,.5-d/w))
def frame(x,y,half=.93,r=.2,t=.07): d=box(x,y,half,r); return max(0,soft(d)-soft(d+t))
out=sys.argv[1]
def edge(x,y,half=.93,r=.2,t=.1): return .62*frame(x,y,half+.05,r+.05,t+.1)
png(out+'/frame.png',lambda x,y:max(frame(x,y,t=.1),soft(box(x,y,.93,.2))*.34),edge)
def stripes(x,y):
    s=((x+y)*3.2)%1.; s=min(s,1-s)*2
    return max(frame(x,y,t=.09),soft(box(x,y,.93,.2))*(.42+.5*(1 if s>.52 else (0 if s<.44 else (s-.44)/.08))))
png(out+'/stripes.png',stripes,edge)
def corners(x,y): return frame(x,y,.99,.24,.12)*(1 if min(abs(x),abs(y))>.42 else 0)
png(out+'/corners.png',corners)
png(out+'/dot.png',lambda x,y:soft(math.hypot(x,y)-.3,.04))
def ring(x,y): d=math.hypot(x,y); return max(soft(abs(d-.8)-.08,.04), soft(d-.8)*.25)
png(out+'/ring.png',ring)
def ticks(x,y): return frame(x,y,.62,.1,.11)*(1 if min(abs(x),abs(y))>.36 else 0)
png(out+'/ticks.png',ticks,lambda x,y:.6*frame(x,y,.67,.13,.21)*(1 if min(abs(x),abs(y))>.31 else 0))
