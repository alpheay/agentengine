# A sea of clouds from above, that repeats: colour and bumps. Puffs are what is near one of many points.
# python3 clouds.py . writes c.png and n.png, which are game/assets/textures/far/clouds.jpg and clouds-normal.jpg.
import zlib, struct, math, sys, random
N=512
random.seed(4)
def png(path, px):
    rows=b''.join(b'\0'+bytes(v for x in range(N) for v in px(x,y)) for y in range(N))
    c=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    open(path,'wb').write(b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',N,N,8,2,0,0,0))+c(b'IDAT',zlib.compress(rows,6))+c(b'IEND',b''))
def layer(cells, depth):
    pts=[[(cx+random.random(),cy+random.random(),random.uniform(.55,1.)) for cx in range(cells)] for cy in range(cells)]
    out=[0.]*(N*N)
    for y in range(N):
        fy=(y+.5)/N*cells; iy=int(fy)
        for x in range(N):
            fx=(x+.5)/N*cells; ix=int(fx); best=0.
            for dy in (-1,0,1):
                for dx in (-1,0,1):
                    px,py,r=pts[(iy+dy)%cells][(ix+dx)%cells]
                    px+=((ix+dx)//cells)*cells; py+=((iy+dy)//cells)*cells
                    d=((px-fx)**2+(py-fy)**2)/(r*r*1.1)
                    if d<1: best=max(best,math.sqrt(1-d)*r)
            out[y*N+x]=best*depth
    return out
a,b,c,d=layer(4,1.),layer(9,.5),layer(20,.24),layer(44,.1)
h=[p+q+r+s for p,q,r,s in zip(a,b,c,d)]
lo,hi=min(h),max(h); h=[(v-lo)/(hi-lo) for v in h]
def mix(p,q,t): return [int(255*(p[i]+(q[i]-p[i])*t)) for i in range(3)]
def color(x,y):
    v=h[y*N+x]; t=min(1,max(0,(v-.12)/.5)); t=t*t*(3-2*t)
    return mix((.50,.58,.76),(.97,.96,.98),t)
def bump(x,y):
    k=26.
    gx=(h[y*N+(x+1)%N]-h[y*N+(x-1)%N])*k; gy=(h[((y+1)%N)*N+x]-h[((y-1)%N)*N+x])*k
    l=math.sqrt(gx*gx+gy*gy+1); return [int((v*.5+.5)*255) for v in (-gx/l,gy/l,1/l)]
png(sys.argv[1]+'/c.png',color); png(sys.argv[1]+'/n.png',bump)
