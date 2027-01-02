import numpy as np, wave, sys
R=44100; D=27.5; N=int(R*D); rng=np.random.default_rng(7)
def put(b,t,s,g=1.0):
    i=int(t*R)
    if i>=N: return
    s=s[:N-i]; b[i:i+len(s)]+=s*g
def env(n,a,d): 
    t=np.arange(n)/R; return np.minimum(1,t/a)*np.exp(-t/d)
f=lambda m:440*2**((m-69)/12)
def pluck(m,d=.28,l=1.0):
    n=int(l*R); t=np.arange(n)/R; w=f(m)
    return (np.sin(2*np.pi*w*t)+.35*np.sin(4*np.pi*w*t)*np.exp(-t/.08)+.12*np.sin(6*np.pi*w*t)*np.exp(-t/.04))*env(n,.004,d)
def bass(m):
    n=int(.42*R); t=np.arange(n)/R; w=f(m)
    return np.tanh(1.6*(np.sin(2*np.pi*w*t)+.4*np.sin(4*np.pi*w*t)))*env(n,.006,.2)
def band(n,lo,hi):
    X=np.fft.rfft(rng.standard_normal(n)); q=np.fft.rfftfreq(n,1/R); X[(q<lo)|(q>hi)]=0
    y=np.fft.irfft(X,n); return y/np.abs(y).max()
def kick():
    n=int(.25*R); t=np.arange(n)/R
    return np.sin(2*np.pi*(52*t+5*(1-np.exp(-t/.022))))*env(n,.002,.09)
def hat(): n=int(.05*R); return band(n,7000,14000)*env(n,.001,.013)
def snap(): n=int(.14*R); return band(n,1200,5000)*env(n,.001,.035)
m=np.zeros(N)
B=.5; ch=[(53,[65,69,72,76]),(50,[62,65,69,72]),(58,[62,65,70,74]),(48,[64,67,70,74])]
for bar in range(14):
    root,c=ch[bar%4]; t0=bar*2
    full=t0>=4 and t0<22
    for k,i in enumerate([0,2,1,3,2,0,3,1]):
        if t0<2 and k%2: continue
        put(m,t0+k*.25,pluck(c[i]+(12 if k in(3,6) else 0)),.17 if full else .15)
    if t0>=2:
        for k in (0,.75,1.25): put(m,t0+k,bass(root-12),.2 if full else .13)
    if full:
        for k in range(4): put(m,t0+k*B,kick(),.42)
        for k in (1,3): put(m,t0+k*B,snap(),.13)
        for k in range(8): put(m,t0+k*.25+(.02 if k%2 else 0),hat(),.05 if k%2 else .03)
for n in (53,65,69,72,76): put(m,26.0,pluck(n,.7,1.5),.14)
m*=np.clip((D-np.arange(N)/R)/.8,0,1)
x=np.zeros(N)
def key(): n=int(.06*R); return band(n,1500+rng.integers(800),5200)*env(n,.0008,.011)
def click(): n=int(.05*R); return (band(n,2200,7000)*env(n,.0005,.006)+np.roll(band(n,1800,6000)*env(n,.0005,.006),int(.028*R))*.5)
def whoosh(l=.4):
    n=int(l*R); return band(n,350,3200)*np.sin(np.pi*np.linspace(0,1,n))**2
def pop(): n=int(.12*R); t=np.arange(n)/R; return np.sin(2*np.pi*(260*t+900*t*t))*env(n,.003,.035)
for t in (.12,3.78,23.1-.1): put(x,t,pop(),.3)
for t in (2.0,9.05,24.0-.5): put(x,t,whoosh(.6),.2)
put(x,6.3,pop(),.22)
for t in (9.0,18.0,19.55+.0,21.0-.15): put(x,t,click(),.5)
put(x,10.2,key(),.8); put(x,10.23,key(),.7); put(x,10.35,whoosh(.35),.15)
T=9.5
for i in range(11): put(x,T+1.7+i*.09,key(),.42+.1*rng.random())
for i in range(4): put(x,T+4.15+i*.1,key(),.42+.1*rng.random())
for i in range(8): put(x,T+5.8+i*.06,key(),.42+.1*rng.random())
put(x,T+6.75,key(),.85)
for t in (17.5,19.0,20.5): put(x,t-.08,whoosh(.25),.14)
for i in range(5): put(x,24.2+i*.07,pop(),.16)
for n,b,g,dr in(("music",m,.416,3.2),("sfx",x,.35,1.6)):
    b=np.tanh(b/np.abs(b).max()*dr)/np.tanh(dr)*g
    w=wave.open(f"{sys.argv[1]}/{n}.wav","wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(R); w.writeframes((b*32767).astype("<i2").tobytes()); w.close()
