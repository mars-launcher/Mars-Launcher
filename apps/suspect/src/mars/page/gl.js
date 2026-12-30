/* ---------- picture code: the land, the planet, the stars and the sky ---------- */
const NOISE=`
float h3(vec3 p){uvec3 q=uvec3(ivec3(floor(p*8.+.5)))*uvec3(1597334673u,3812015801u,2798796415u);uint n=(q.x^q.y^q.z)*1597334673u;n=(n^(n>>15))*2246822519u;n^=n>>13;return float(n>>8)/16777216.;}
float n3(vec3 x){vec3 i=floor(x),f=fract(x);f=f*f*f*(f*(f*6.-15.)+10.);
 return mix(mix(mix(h3(i),h3(i+vec3(1,0,0)),f.x),mix(h3(i+vec3(0,1,0)),h3(i+vec3(1,1,0)),f.x),f.y),
  mix(mix(h3(i+vec3(0,0,1)),h3(i+vec3(1,0,1)),f.x),mix(h3(i+vec3(0,1,1)),h3(i+vec3(1,1,1)),f.x),f.y),f.z);}
float fbm(vec3 p,int o){float a=.5,s=0.;for(int i=0;i<o;i++){s+=a*n3(p);p=mat3(.0,.8,.6,-.8,.36,-.48,-.6,-.48,.64)*p*2.03+3.1;a*=.5;}return s;}
float ridge(vec3 p,int o){float a=.5,s=0.;for(int i=0;i<o;i++){float v=2.*n3(p)-1.;v=1.-sqrt(v*v+.004);s+=a*v*v;p=p*2.07+5.3;a*=.5;}return s;}`;
/* The ground that can be seen: all the way round, from 20 degrees south to 38 north. x = height, y = colour. */
const LAND=`#version 300 es
precision highp float;uniform vec2 R;out vec4 O;const float PI=3.14159265,LA=-.349,LR=1.012;${NOISE.replace('.004','.09')}
float sq(float x){return x*x;}
vec2 crater(vec2 a,float n,float keep,float sd){float c=cos(a.y);vec2 p=a*n/(2.*PI),i=floor(p),f=p-i,o=vec2(0);
 for(int y=-1;y<2;y++)for(int x=-1;x<2;x++){vec2 g=vec2(x,y),id=i+g;id.x=mod(id.x,n);vec3 k=vec3(id,sd);float on=smoothstep(0.,.16,keep-h3(k+.5));if(on<=0.)continue;
  float r=h3(k+7.1);r=.13+.28*r*r*r;vec2 d=g+.25+.5*vec2(h3(k+13.7),h3(k+29.3))-f;d.x*=c;float an=atan(d.y,d.x),l=length(d)/r;
  l*=1.+.055*sin(an*3.+h3(k)*6.3)+.035*sin(an*7.+h3(k+3.)*6.3);if(l>2.4)continue;float w=r*2.*PI/n,D=.36*(1.-exp(-w/.050)),age=h3(k+41.);
  float e=l-1.03,rim=.52*exp(-sq(e*(e<0.?6.:3.))),bowl=-smoothstep(1.04,mix(.05,.42,smoothstep(.02,.06,w)),l),ej=.09*smoothstep(2.4,1.1,l)*smoothstep(.86,1.12,l);
  o.x+=on*D*(bowl*(1.-.45*age)+rim*(1.-.6*age)+ej);o.y+=on*(1.-age)*(.9*exp(-sq((l-1.15)*2.6))-.55*smoothstep(.95,.5,l));}
 return o;}
void main(){vec2 a=gl_FragCoord.xy/R*vec2(2.*PI,LR)+vec2(0,LA);vec3 o=vec3(cos(a.y)*cos(a.x),sin(a.y),cos(a.y)*sin(a.x));
 vec3 w=vec3(fbm(o*2.3,5),fbm(o*2.3+7.,5),fbm(o*2.3+13.,5))-.5,q=o+.34*w;
 float land=fbm(q*2.6,9),mount=ridge(q*6.8,8),hill=smoothstep(.42,.60,land+.2*w.y);
 float h=.30+.46*land+.22*mount*mount*hill;
 vec3 vc=vec3(cos(.20)*cos(4.3),sin(.20),cos(.20)*sin(4.3));float vd=distance(o,vc)/.17,young=smoothstep(.55,1.6,vd);
 float pit=.38+.62*smoothstep(.40,.58,fbm(o*1.9+20.,4));vec2 c=vec2(0);
 c+=crater(a,30.,.56,1.)+crater(a,64.,.62*pit,2.)+crater(a,130.,.60*pit,3.)+crater(a,280.,.46*pit,4.)+crater(a,600.,.40*pit,5.);
 h+=c.x*young;h+=.26*exp(-vd*vd*2.4)-.06*smoothstep(.20,.10,vd);
 vec3 e=o+.10*w;h+=.13*(ridge(e*13.+3.,6)-.30)*(.35+.65*hill)+.15*(fbm(e*26.,8)-.5)+.034*(fbm(o*170.,5)-.5);
 float streak=fbm(vec3(a.y*20.+2.*w.x,cos(a.x)*2.6,sin(a.x)*2.6),3);
 float t=smoothstep(.34,.68,fbm((o+.18*w)*2.2+4.,9))*.80+.07;t+=.16*(streak-.5)+.34*(fbm(e*19.,7)-.5)+.22*(fbm(o*90.,5)-.5)+.17*c.y*young-.24*mount*mount*hill;
 O=vec4(clamp(h,0.,1.),clamp(t,0.,1.),0.,1.);}`;
/* The planet: each point is found by stepping through the hills, so peaks really stand up and cast shadows. */
const PLANET=`#version 300 es
precision highp float;precision highp sampler2D;uniform vec2 R,C;uniform vec2 U,L;uniform float S,T,A,Q;uniform sampler2D M;out vec4 O;
const float PI=3.14159265,AMP=.018,LA=-.349,LR=1.012;const vec3 AX=vec3(.9848,.1736,0.),EY=vec3(-.1736,.9848,0.);
vec2 at(vec3 d){return vec2((atan(d.z,dot(d,EY))-T)/(2.*PI),(asin(clamp(dot(d,AX),-1.,1.))-LA)/LR);}
vec3 tint(float t){vec3 c=mix(vec3(.050,.014,.009),vec3(.185,.041,.014),smoothstep(0.,.34,t));c=mix(c,vec3(.42,.135,.050),smoothstep(.26,.66,t));return mix(c,vec3(.66,.300,.150),smoothstep(.70,1.,t));}
void main(){vec2 p=(gl_FragCoord.xy-C)/S;float q=dot(p,p),r=sqrt(q),u=S/1386.;vec3 sun=normalize(vec3(L,-.20));
 float side=clamp(.72+.75*p.x,.45,1.),sd=(r-(1.-AMP*.36))*1386.,d=max(sd,0.),line=exp(-sd*sd/6.5);
 vec3 air=vec3(.40,.24,.12)*smoothstep(0.,-4.,sd)+vec3(1.,.72,.44)*line*.62+vec3(.96,.36,.15)*exp(-d/17.)*.42+vec3(.62,.18,.10)*exp(-d/80.)*.36;air*=side;
 // the sun: a small disc in the direction the light comes from
 float sl0=length(gl_FragCoord.xy-U)/Q;air+=vec3(1.,.97,.90)*(1.6*smoothstep(8.5,6.,sl0)+.85*exp(-sl0/9.))+vec3(1.,.80,.58)*.30*exp(-sl0/38.)+vec3(.95,.50,.30)*.13*exp(-sl0/150.);
 vec3 col=min(air,1.);float al=clamp(max(air.r,max(air.g,air.b))*1.1,0.,1.);
 float z0=sqrt(max(1.-q,1e-4));vec2 uv0=at(vec3(p,z0)),gx=dFdx(uv0),gy=dFdy(uv0);gx.x-=round(gx.x);gy.x-=round(gy.x);
 if(r<1.){float ri=1.-AMP*1.05,z1=r<ri?sqrt(ri*ri-q):-z0,lod=max(0.,log2(8192./(2.*PI*S))),g=clamp(1.-z0*1.5,0.,1.);int N=int(mix(6.,26.,g));
  float dz=(z1-z0)/float(N),z=z0,was=AMP*.5;bool hit=false;
  for(int i=0;i<N;i++){float n=z+dz;vec3 P=vec3(p,n);float l=length(P),s=l-1.+AMP*(1.-textureLod(M,at(P/l),lod+.8*g).r);
   if(s<0.){float a=z,b=n,fa=was,fb=s;for(int k=0;k<3;k++){float m=mix(a,b,clamp(fa/(fa-fb),.08,.92));P=vec3(p,m);l=length(P);s=l-1.+AMP*(1.-textureLod(M,at(P/l),lod).r);if(s<0.){b=m;fb=s;}else{a=m;fa=s;}}z=b;hit=true;break;}was=s;z=n;}
  if(hit){vec3 o=normalize(vec3(p,z));vec2 uv=at(o);float sl=dot(o,AX),cl=sqrt(1.-sl*sl);vec3 ta=(AX-o*sl)/cl,to=normalize(cross(AX,o));
   vec2 e=vec2(1./8192.,1./1280.)*exp2(lod);vec4 m=textureGrad(M,uv,gx,gy);
   #define H(k) textureGrad(M,k,gx,gy).r
   vec2 sp=vec2(H(uv+vec2(e.x,0))-H(uv-vec2(e.x,0)),H(uv+vec2(0,e.y))-H(uv-vec2(0,e.y)))*AMP/(2.*e*vec2(2.*PI*cl,LR));
   vec2 sl2=sp*(2.0+2.2*smoothstep(.75,.15,o.z));vec3 nn=normalize(o-to*sl2.x-ta*sl2.y);
   float up=dot(sun,o);vec2 lay=vec2(dot(sun,to),dot(sun,ta));float hz=max(length(lay),.05),te=max(up,.03)/hz;vec2 go=lay/hz/vec2(2.*PI*cl,LR);
   float sh=1.,len=min(AMP*.75/te,.085);for(int i=1;i<=10;i++){float s=len*pow(float(i)/10.,1.4),ray=m.r+.006+s*te/AMP;sh=min(sh,1.-(textureLod(M,uv+go*s,lod+.4+float(i)*.1).r-ray)*AMP/(s*.11));}sh=clamp(sh,0.,1.);
   float b1=textureLod(M,uv,lod+5.5).r,b2=textureLod(M,uv,lod+3.2).r,cav=(m.r-b1)*1.5+(m.r-b2)*2.2,ao=clamp(1.+1.3*min(cav,0.),.36,1.),steep=smoothstep(.22,.75,length(sp));
   vec3 alb=tint(m.g);alb=mix(alb,alb*vec3(.52,.42,.40),steep*.7);alb*=1.+.55*clamp(cav,0.,.6);
   float lit=max(dot(nn,sun),0.)*sh*smoothstep(-.04,.16,up);
   vec3 li=vec3(3.4,2.75,2.15)*lit*mix(.75,1.,ao)*mix(.70,1.,smoothstep(.15,.75,o.z))+vec3(.20,.105,.085)*ao*(.55+.45*dot(nn,o));vec3 c=alb*li;
   float mx=max(c.r,max(c.g,c.b))+1e-5,tm=mx*(2.2*mx+.10)/(mx*(2.1*mx+.62)+.10);c=mix(c/mx*tm,c*(2.2*c+.10)/(c*(2.1*c+.62)+.10),.25);c=pow(clamp(c,0.,1.),vec3(1./2.2));
   float zz=max(o.z,0.),hz2=pow(1.-zz,7.);c=mix(min(c,vec3(1.,.74,.50)),vec3(.90,.41,.19)*side,clamp(hz2*.62,0.,1.));c+=vec3(1.,.66,.38)*(line*.26+pow(1.-zz,30.)*.16)*side;col=c;al=1.;}}
 col+=(fract(52.9829189*fract(dot(gl_FragCoord.xy,vec2(.06711056,.00583715))))-.5)/255.;O=vec4(max(col,0.)*A,al*A);}`;
/* Stars are single points: each has its own beat. The last 48 points make a shooting star now and then. */
const STAR_V=`#version 300 es
precision highp float;uniform vec2 R;uniform float t,D,N;out vec4 c;out float big;float h(float n){return fract(sin(n*12.9898+4.1414)*43758.5453);}
void main(){float i=float(gl_VertexID);vec2 p;float s;if(i<N){float m=h(i+.31),b=pow(m,7.),w=h(i+3.3);p=vec2(h(i+17.7),fract(h(i+59.1)+t*(.0016+.0022*b)));
  float a=sin(t*(1.1+4.2*w)+w*41.),k=sin(t*(.7+2.3*h(i+5.))+w*17.),tw=.5+.5*a*(.6+.4*k);tw=mix(1.,.12+1.25*tw*tw,.60+.40*h(i+8.));
  vec3 q=mix(vec3(1.,.80,.64),vec3(.78,.87,1.),smoothstep(.2,.8,h(i+2.)));s=mix(1.7,2.6,h(i+6.))+b*11.;big=b>.35?1.:0.;c=vec4(q*(.34+.5*h(i+4.)+b)*tw,1.);}
 else{float j=i-N,cy=9.,n=floor(t/cy),x=mod(t,cy)-1.2-4.*h(n+.7),g=x>0.&&x<1.1?1.:0.,sd=h(n+3.)<.5?-1.:1.;vec2 v=vec2(sd*(.62+.3*h(n+1.)),-.30-.2*h(n+2.));
  vec2 hd=vec2(.5-sd*(.05+.4*h(n+5.)),.80+.16*h(n+6.))+v*x*vec2(R.y/R.x,1.)*.55;p=hd-v*vec2(R.y/R.x,1.)*j*.0032;float f=1.-j/48.;s=1.2+1.9*f;big=0.;c=vec4(vec3(1.,.90,.78)*f*f*sin(clamp(x/1.1,0.,1.)*3.1416)*g,1.);}
 gl_Position=vec4(p*2.-1.,0.,1.);gl_PointSize=max(s*D,1.);}`;
const STAR_F=`#version 300 es
precision highp float;in vec4 c;in float big;out vec4 O;void main(){vec2 p=gl_PointCoord*2.-1.;float d=dot(p,p),k=big>.5?exp(-d*26.)*1.5+exp(-d*5.)*.22+.55*(exp(-abs(p.x)*22.)*exp(-abs(p.y)*4.)+exp(-abs(p.y)*22.)*exp(-abs(p.x)*4.)):exp(-d*2.4);
 vec3 q=c.rgb*k*smoothstep(1.,.6,d);O=vec4(q,min(max(q.r,max(q.g,q.b)),1.));}`;
const SKY=`#version 300 es
precision highp float;uniform vec2 R;out vec4 O;${NOISE}
void main(){vec2 px=gl_FragCoord.xy,a=px/R,q=(px-.5*R)/R.y;vec3 w=vec3(q*1.15,2.);w+=.6*(vec3(fbm(w*1.4,5),fbm(w*1.4+9.,5),0.)-.5);
 float gas=fbm(w*2.1,8),wisp=ridge(w*2.4+4.,7),low=smoothstep(1.02,.42,a.y);
 vec3 c=vec3(.014,.018,.030)+vec3(.022,.046,.080)*smoothstep(.35,1.05,a.x)*smoothstep(.45,1.,a.y);
 c+=vec3(.235,.070,.050)*low*(.16+1.55*pow(gas,2.1))*(1.-.45*abs(a.x-.55));c+=vec3(.20,.045,.055)*pow(gas,3.4)*1.1*smoothstep(1.1,.6,a.y);c+=vec3(.045,.05,.085)*pow(fbm(w*1.7+17.,6),3.)*smoothstep(.5,1.,a.y)*2.;c*=1.-.34*smoothstep(.42,.80,wisp);
 O=vec4(c+(h3(vec3(px,1.))-.5)/255.*1.6,1.);}`;
function gl2(c,alpha){const g=c.getContext('webgl2',{alpha:!!alpha,premultipliedAlpha:true,antialias:false,preserveDrawingBuffer:!alpha,powerPreference:'low-power'});if(!g)return null;
 const sh=(t,x)=>{const o=g.createShader(t);g.shaderSource(o,x);g.compileShader(o);if(!g.getShaderParameter(o,g.COMPILE_STATUS))console.error(g.getShaderInfoLog(o));return o};
 g.bindBuffer(g.ARRAY_BUFFER,g.createBuffer());g.bufferData(g.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),g.STATIC_DRAW);g.enableVertexAttribArray(0);g.vertexAttribPointer(0,2,g.FLOAT,false,0,0);
 const prog=(f,v)=>{const p=g.createProgram();g.attachShader(p,sh(g.VERTEX_SHADER,v||'#version 300 es\nin vec2 a;void main(){gl_Position=vec4(a,0,1);}'));g.attachShader(p,sh(g.FRAGMENT_SHADER,f));g.bindAttribLocation(p,0,'a');g.linkProgram(p);if(!g.getProgramParameter(p,g.LINK_STATUS))console.error(g.getProgramInfoLog(p));p.u={};return p};
 const draw=(p,w,h,v,dots)=>{g.useProgram(p);g.viewport(0,0,w,h);for(const k in v){const l=p.u[k]??(p.u[k]=g.getUniformLocation(p,k)),x=v[k];Array.isArray(x)?g.uniform2f(l,x[0],x[1]):g.uniform1f(l,x)}g.drawArrays(dots?g.POINTS:g.TRIANGLES,0,dots||3)};
 const target=(w,h,mips,fmt)=>{const t=g.createTexture();g.bindTexture(g.TEXTURE_2D,t);g.texStorage2D(g.TEXTURE_2D,mips?Math.floor(Math.log2(Math.max(w,h)))+1:1,fmt||g.RGBA8,w,h);const f=g.createFramebuffer();g.bindFramebuffer(g.FRAMEBUFFER,f);g.framebufferTexture2D(g.FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,t,0);return{t,f,w,h}};
 return{g,prog,draw,target}}
