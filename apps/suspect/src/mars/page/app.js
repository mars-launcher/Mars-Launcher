/* ---------- settings ---------- */
const $=s=>document.querySelector(s),el=(t,c,h)=>{const e=document.createElement(t);if(c)e.className=c;if(h!=null)e.innerHTML=h;return e};
const S={},V={};TABS.forEach(([t,gs])=>gs.forEach(([g,tag,rs])=>rs.forEach(r=>{r.tab=t;r.tag=tag;S[r.k]=r;V[r.k]=r.d})));
/* What the launcher says: v = the values its files have ("file:key"), card, found = other launchers' saves, cache = bytes of shaders. A page opened by itself shows an example. */
const HOST=window.HOST||{v:{'s:resolution':'1920x1080','s:upscaler':'fsr','s:upscaler_mode':'quality','s:frame_rate':'120','s:ray_tracing':'hardware'},card:{name:'AMD Radeon RX 6900 XT',maker:'AMD',mb:16368,small:false},found:[{id:0,n:'Suspect',files:64,bytes:4900000,at:1798360000,p:'C:\\Suspect\\native\\home'}],cache:1394000000,unused:212000000,warm:'fully',rage:{rows:['rage_cores','rage_queue','rage_copies','rage_reserve','rage_room','rage_priority'],less:0},save:true,mouse:true,player:'Main save',modes:{vulkan:0,warp:15639213}};
const tell=(...a)=>window.chrome?.webview?.postMessage(a.join('\n'));
const FAMS=[[/RX 9\d{3}/,'RDNA 4'],[/RX 7\d{3}|\b7[4-9]0M|8[4-9]0M/,'RDNA 3'],[/RX 6\d{3}|680M|660M/,'RDNA 2'],[/RX [45]\d0/,'Polaris 20'],[/RTX.* 50\d0/,'Blackwell'],[/RTX.* 40\d0/,'Ada Lovelace'],[/RTX.* 30\d0/,'Ampere'],[/(RTX.* 20|GTX 16)\d0/,'Turing'],[/Arc.* B\d/,'Battlemage'],[/Arc/,'Alchemist']];
const MINE=(c=>{const maker=['NVIDIA','Intel'].includes(c?.maker)?c.maker:'AMD';return{maker,small:!!c&&c.mb<9000,fam:FAMS.find(f=>f[0].test(c?.name||''))?.[1]||{AMD:'RDNA 2',NVIDIA:'Ampere',Intel:'Alchemist'}[maker]}})(HOST.card);
let card=(t=>{const[maker,fam,s]=(t||'').split('/');return s?{maker,fam,small:s==='8'}:{...MINE}})(HOST.v['p:card']);
/* The words the files keep, as the page shows them. One the page has no choice for is shown as it is, so that nothing set elsewhere is lost. */
const TK='This is for Mars\'s own controls. TrueKeys has the keyboard and mouse now. To use this, set Key layout to Mars under Mouse & keys.';
Object.values(S).forEach(r=>{if(!r.s)return;if(r.s[0]==='k'&&!HOST.mouse){r.no='Start the game once first. That makes the file this is kept in.';return}
 const kept=HOST.v[r.s.replace(/^u/,'s')],same=(a,b)=>a.toLowerCase()===b.toLowerCase()||(a!==''&&b!==''&&+a===+b);if(kept==null){if(r.k==='ray_tracing'&&(MINE.small||MINE.fam==='RDNA 2'))V[r.k]='Off';if(r.k==='frame_generator'&&!/Blackwell|Ada/.test(MINE.fam))V[r.k]='FSR';return}
 let i=r.v.findIndex(v=>same(v,kept));if(i<0&&(same(kept,'default')||same(kept,'auto')))return;if(i<0){i=r.v.push(kept)-1;r.c=[...r.c,kept]}V[r.k]=r.c[i]});
/* (The game leaves it off by itself there: `rage.rs`.) */
if(HOST.card&&HOST.card.mb<9728)S.rage_mode.no='Your graphics card needs at least 10 GB of memory for this.';
/* The parts of Rage Mode that are on, in the order they are left out after a crash, and which of them are left out now. */
const rageOn=()=>HOST.rage.rows.map(k=>S[k]).filter(r=>V[r.k]!==(r.d==='On'?'Off':r.d)),rageLess=()=>Math.min(HOST.rage.less,rageOn().length),rageSays=()=>{if(V.rage_mode!=='On')return'Off';const l=rageLess();return l?`On, ${l} left out`:'On'};
const why=r=>r.no||(r.x==='new'?'Planned for Mars. Not built yet.':r.own&&V.pc_controls==='TrueKeys'?TK:'');
/* Choices that need someone else's add-on. Its button asks first; yes has the launcher fetch it from its makers (`added` says how that went). */
const ADDON={
 noexcuse:{name:'unofficial FSR 4',native:()=>card.maker==='AMD'&&card.fam==='RDNA 4',can:()=>card.maker==='AMD'&&/RDNA/.test(card.fam),
  lead:"Native FSR 4 frame generation isn't supported on your card.",no:'Unofficial FSR 4 needs a Radeon RX 6000 or newer.',
  points:['NoExcuse-FG by versodv. It is not from AMD or Mars. Its licence allows personal use only: Yes means you accept it.','Yes downloads its official release (12 MB) from github.com/versodv/noexcuse-fg and runs its own setup, which downloads Microsoft\'s shader compiler. AMD\'s FSR files come from your PC, or from AMD.','Setting up takes a few minutes and opens a black window. Leave it until it closes.','Single-player only. Makes 2x to 6x frames, by its maker\'s account.','Not tested in Mars: it may do nothing or crash the game. Choose FSR 3.1 to stop using it.'],fetch:true},
 optiscaler:{name:'OptiScaler',native:()=>false,can:()=>card.fam!=='Polaris 20',
  lead:'This needs OptiScaler, an unofficial add-on.',no:"OptiScaler isn't offered for this card.",
  points:['OptiScaler is a free open-source add-on. It is not from Mars or Intel.','XeSS makes 3x and 4x only on Intel Arc cards. On other cards it stops at 2x.','Yes downloads its official release (70 MB) from github.com/optiscaler/OptiScaler and unpacks it for you.','Not tested in Mars: it may do nothing or crash the game. Turn OptiScaler off to stop using it.'],fetch:true}};
HOST.addons??={};
const SAME="The game asks for NVIDIA's DLSS frames, and AMD's FSR 3 would draw them anyway. You gain nothing over FSR, which Mars already has.";
ADDON.nukems={name:'FSR',same:true,native:()=>ownFrames(),can:()=>true,lead:'DLSS to FSR 3 makes the same frames as FSR.',no:'',plain:SAME,points:[SAME]};
const getOf=n=>ADDON[n].get||n;
/* The warning behind an orange star: drawn above everything, so no list cuts it off. */
function hint(host,tip,held){tip.popover='manual';
 const hide=()=>tip.matches(':popover-open')&&tip.hidePopover(),show=()=>{if(held?.()||!tip.isConnected||tip.matches(':popover-open'))return;tip.showPopover();const r=host.getBoundingClientRect(),w=tip.offsetWidth,h=tip.offsetHeight;
  tip.style.left=Math.max(8,Math.min(r.right-w,innerWidth-w-8))+'px';tip.style.top=Math.max(8,r.bottom+h+8>innerHeight?r.top-h-8:r.bottom+8)+'px'};
 host.addEventListener('pointerenter',show);host.addEventListener('pointerleave',hide);host.addEventListener('focus',()=>host.matches(':focus-visible')&&show());host.addEventListener('blur',hide)}
let ask=null,fetching='';
const addonOf=(r,o)=>r.addon?.[o]&&ADDON[r.addon[o]],locked=(r,o)=>{const a=addonOf(r,o);return!!a&&!a.native()&&!HOST.addons[getOf(r.addon[o])]},tip=a=>`<b>${a.lead}</b><ul class="more">${a.points.map(t=>`<li>${t}</li>`).join('')}</ul>`;
function answer(r,o,yes){if(!yes){ask=null;after();return}if(addonOf(r,o).same){ask=null;put('frame_generator','FSR');return}fetching=getOf(r.addon[o]);list(true);tell('addon',fetching)}
function asking(r){const a=addonOf(r,ask.o),d=el('div','ask'),p=el('p','',`${a.lead}${a.can()?'':' '+a.no}`);p.setAttribute('role','status');d.append(p);if(a.plain&&a.can())d.append(el('p','plain',a.plain));
 if(fetching){d.append(el('span','none',a.fetch?`Downloading and setting up ${a.name}. This takes a few minutes…`:`Opening the ${a.name} download page…`));return d}
 const b=(t,c,f)=>{const x=el('button',c,t);x.onclick=f;d.append(x)};
 if(a.can()){const q=el('span','q',`${a.same?'Use FSR instead':a.fetch?`Download and set up ${a.name}`:`Open the ${a.name} download page`}? <span class="star" tabindex="0" aria-label="About this add-on">*<span class="tip" role="tooltip">${tip(a)}</span></span>`);hint(q.querySelector('.star'),q.querySelector('.tip'));d.append(q);b('Yes','btn yes',()=>answer(r,ask.o,true));b('No','btn',()=>answer(r,ask.o,false))}
 else b('OK','btn',()=>answer(r,ask.o,false));return d}
/* How the game is drawn is one value, so two modes are never on at once; each switch shows and sets it. */
const MODES=Object.values(S).filter(r=>r.mode),modes=()=>MODES.forEach(r=>V[r.k]=V.graphics_mode===r.mode?'On':'Off');modes();
let saved={...V},tab='Picture',at='picture_preset',page='',query='',savedCard={...card};
const nv=()=>card.maker==='NVIDIA',shows=r=>{const need=r.x==='nv'||r.tag==='nv'?'NVIDIA':r.x==='amd'?'AMD':'';return!need||need===card.maker},away=r=>r.hide||r.on&&V[r.on]!=='On'||r.when&&(r.when[0]==='upscaler'&&V.upscaler==='Auto'?(nv()?'DLSS':'FSR'):V[r.when[0]])!==r.when[1];
/* What each architecture can do: only Blackwell makes more than one extra frame, and only Ada and Blackwell use NVIDIA's own way of making them. */
const ownFrames=()=>nv()&&/Blackwell|Ada/.test(card.fam),most=()=>{const by=V.frame_generator;
 if(by==='DLSS')return card.fam==='Blackwell'?'6x':'2x';
 if(by==='FSR')return V.fsr_fg_model==='FSR 4'&&card.maker==='AMD'&&/RDNA [23]/.test(card.fam)?'6x':'2x';
 return card.maker==='Intel'&&by==='XeSS'?'4x':'2x'};
/* A multiplier the newly chosen maker can't make goes back to 2x. */
const fit=()=>{if(parseInt(V.frame_generation)>parseInt(most()))V.frame_generation='2x'};
const choices=r=>r.k==='upscaler'?(nv()?r.c:r.c.filter(c=>c!=='DLSS')):r.k==='frame_generation'?r.c.slice(0,parseInt(most())):r.k==='dlss_fg_model'?[ownFrames()?'DLSS':'DLSS to FSR 3']:r.c;
if(!/Blackwell|Ada/.test(MINE.fam))S.frame_generator.d='FSR';
const num=x=>parseFloat(String(x).replace(/[^0-9.+-]/g,''))||0;
/* The presets of the menu over the game (`f1/picture.rs`), without its light estimate, which the lighting page has */
const PRE={'Ultra performance':{console:'Series S',upscaler_mode:'Performance',ray_tracing:'Off',texture_detail:'2 levels down',light_estimate:'Off',reflection_estimate:'Off'},
 Low:{console:'Series S',upscaler_mode:'Performance',ray_tracing:'Off',texture_detail:'1 level down'},Medium:{console:'Series S',upscaler_mode:'Quality',ray_tracing:'Off',texture_detail:'1 level down'},
 High:{console:'Series X',upscaler_mode:'Quality',ray_tracing:'Off',texture_detail:'1 level down'},'Very high':{console:'Series X',upscaler_mode:'Native',ray_tracing:'Ray tracing',texture_detail:'Full'},
 'Max (highest quality)':{console:'Series X',upscaler_mode:'Native',ray_tracing:'Ray tracing',texture_detail:'Full',resolution:'3840 × 2160'}};
const inPreset=new Set(Object.values(PRE).flatMap(Object.keys));
function put(k,v){if(fetching&&locked(S[k],v))return;
 if(locked(S[k],v)){ask={k,o:v};if(page!=='settings'){go('settings');setTab(S[k].tab)}pickRow(k);list(true);$('#list .ask')?.scrollIntoView({block:'nearest'});return}
 if(ask?.k===k)ask=null;if(V[k]===v){list(true);return}if(addonOf(S[k],v)===ADDON.optiscaler)V.optiscaler='On';if(k==='optifg'&&v!=='Off')V.frame_generation='Off';const m=S[k].mode;if(m){V.graphics_mode=v==='On'?m:'native';modes();if(v==='On')tell('check',m)}V[k]=v;if(k==='picture_preset'&&PRE[v])Object.assign(V,PRE[v]);else if(inPreset.has(k))V.picture_preset='Custom';after()}
function after(){fit();list(true);info();dock();bar();if(page==='card')sets()}

/* ---------- what settings cost ----------
   A rough guide, never a frame rate: each setting's own rating (data.json `i`) times how far up its cheapest-to-dearest list it is. */
const UP={resolution:['1280 × 720','1664 × 936','1920 × 1080','1920 × 1200','2560 × 1080','Auto','2560 × 1440','2560 × 1600','3440 × 1440','3840 × 1600','5120 × 1440','3840 × 2160'],
 supersampling:0,upscaler_mode:['Ultra performance','Performance','Balanced','Quality','Ultra quality','Native'],ray_tracing:['Off','Ray tracing'],ares:['Off','Performance','Balanced','Quality','Mock ray tracing'],texture_detail:['2 levels down','1 level down','Full'],sharper_textures:0,draw_distance:0};
const PARTS=['Graphics card','Processor','Card memory','PC memory'];
const part=(k,v)=>{const l=UP[k]||S[k].c,i=l.indexOf(v);return(i<0?l.indexOf(S[k].d):i)/(l.length-1)};
/* Ares does nothing with ray tracing on, and with no upscaler the game draws at full size. */
const used=k=>k==='ares'&&V.ray_tracing!=='Off'?'Off':k==='upscaler_mode'&&V.upscaler==='Off'?'Native':V[k];
const load=j=>{let a=0,b=0;for(const k in UP){const w=S[k]?.i?.[j]||0;a+=w*part(k,used(k));b+=w}return b?a/b:0},word=x=>x<.4?'Low':x<.7?'Medium':'High';
function badge(r){if(!(r.k in UP)||!r.i||why(r))return null;const d=part(r.k,V[r.k])-part(r.k,r.d);if(Math.abs(d)<.01)return null;const fps=r.i[0]||r.i[1];
 return el('span','badge'+(d>0?' cost1':''),fps?(d>0?'Fewer FPS':'More FPS'):(d>0?'More memory':'Less memory'))}
/* How big the starting picture is at each upscaling quality (AMD's and NVIDIA's usual steps) */
const SCALE={'Native':100,'Ultra quality':77,'Quality':67,'Balanced':59,'Performance':50,'Ultra performance':33};

/* ---------- icons ---------- */
const teeth=(()=>{let p='';for(let i=0;i<8;i++)for(const[a,r]of[[-15,7.4],[-9.5,10.7],[9.5,10.7],[15,7.4]]){const t=(i*45+a)*Math.PI/180;p+=(p?'L':'M')+(12+r*Math.sin(t)).toFixed(2)+' '+(12-r*Math.cos(t)).toFixed(2)}return p+'Z'})();
const IC={gear:`<path fill-rule="evenodd" d="${teeth}M12 8.300a3.700 3.700 0 1 0 0 7.400 3.700 3.700 0 0 0 0-7.400Z"/>`,
 bulb:'<path d="M12 5.300a5.300 5.300 0 0 0-3.100 9.600c.7.500 1 1.100 1 1.900h4.200c0-.8.3-1.400 1-1.900A5.300 5.300 0 0 0 12 5.300Z"/><path class="l" style="stroke-width:1.600" d="M10 19h4M10.800 21.600h2.400M12 1.200v1.700M1.800 10.600h2M20.200 10.600h2M4.700 3.500 6 4.800M19.300 3.500 18 4.800"/>',
 grow:'<path class="l" style="stroke-width:1.800;stroke-dasharray:2.600 2.400;stroke-linecap:butt" d="M2.500 2.500h19v19h-19z"/><path d="M3 12.500h8.500V21H3z"/><path class="l" d="m13.200 10.800 4.600-4.600M13.600 6h4.400v4.400"/>',
 flame:'<path fill-rule="evenodd" d="M12.600 1c.9 3.600-.5 5.500-2.400 7.700C8.400 10.700 5 13 5 16.300 5 20 8 23 12 23s7-3 7-6.700c0-2.800-1.300-4.800-2.600-6.300-.3 1.500-.9 2.500-2 3.200C14.900 8.900 15 4.300 12.600 1ZM12 20.800c-1.700 0-2.900-1.200-2.900-2.700 0-1.700 1.500-2.700 2.700-4.300 1.500 1.300 3.100 2.500 3.100 4.300 0 1.500-1.200 2.700-2.900 2.700Z"/>',
 bolt:'<path d="M14.200 1 4.400 13.400h6.200L8.800 23 19.600 9.800h-6.700Z"/>',
 watch:'<circle class="l" cx="12" cy="13.800" r="8"/><path class="l" d="M12 9.400v4.700h3M9.300 2.200h5.400M18.500 6.600l1.300-1.300"/>',
 cube:'<path d="M12 1.500 21.500 6.200 12 10.900 2.500 6.200ZM2 8l9.200 4.500v10L2 18ZM22 8l-9.200 4.500v10L22 18Z"/>',
 picture:'<path class="l" d="M2.800 4.500h18.400v15H2.800z"/><path d="m4 18 5.300-6.400 3.900 4.400 2.600-2.600L20.500 18Z"/><circle cx="16.300" cy="8.900" r="1.700"/>',
 spark:'<path d="M10.500 2.500 13 9.500l7 2.500-7 2.500-2.500 7-2.500-7-7-2.500 7-2.500ZM19 2l.9 2.600 2.600.9-2.600.9L19 9l-.9-2.600-2.600-.9 2.600-.9Z"/>',
 chip:'<path fill-rule="evenodd" d="M6 5h12a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Zm3 4v6h6V9Z"/><path class="l" style="stroke-width:1.700" d="M8.500 4.200V2M12 4.200V2M15.500 4.200V2M8.500 22v-2.200M12 22v-2.200M15.500 22v-2.200M4.200 8.500H2M4.200 12H2M4.200 15.500H2M22 8.500h-2.200M22 12h-2.200M22 15.500h-2.200"/>',
 screen:'<path class="l" d="M2.500 4h19v12.500h-19zM8.500 20.500h7M12 16.500v4"/>',
 speaker:'<path d="M3 9v6h4l5.500 4.600V4.400L7 9Z"/><path class="l" d="M16 8.700a4.800 4.800 0 0 1 0 6.600M18.700 5.800a9 9 0 0 1 0 12.400"/>',
 mouse:'<rect class="l" x="5.500" y="2.500" width="13" height="19" rx="6.500"/><path class="l" d="M12 6.500v3.500"/>',
 pad:'<path fill-rule="evenodd" d="M7.500 6h9a5.200 5.200 0 0 1 5 4.200l1.100 5.500a2.700 2.700 0 0 1-4.800 2.100L15.500 15h-7l-2.300 2.800a2.700 2.700 0 0 1-4.800-2.100l1.100-5.500a5.200 5.200 0 0 1 5-4.200Zm-.3 2.700v1.500H5.700v1.600h1.500v1.500h1.600v-1.500h1.500v-1.600H8.800V8.700Zm9.300.6a1.100 1.100 0 1 0 0 2.200 1.100 1.100 0 0 0 0-2.200Z"/>',
 bars:'<path d="M3.500 11.500h4V21h-4zM10 3h4v18h-4zM16.500 8h4v13h-4z"/>',
 play:'<circle class="l" cx="12" cy="12" r="9.300"/><path d="M9.500 7.300v9.400L17 12Z"/>',
 planet:'<path fill-rule="evenodd" d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20ZM8.300 6.700a2.300 2.300 0 1 1 0 4.600 2.300 2.300 0 0 1 0-4.600Zm7 5.500a3 3 0 1 1 0 6 3 3 0 0 1 0-6Zm.4-6.200a1.200 1.200 0 1 1 0 2.400 1.200 1.200 0 0 1 0-2.400Z"/>',
 sliders:'<path class="l" d="M3 7h9M18 7h3M3 17h3M12 17h9"/><circle cx="15" cy="7" r="2.900"/><circle cx="9" cy="17" r="2.900"/>',
 flask:'<path class="l" d="M8.500 2.500h7M10 2.500v6.200L4.600 18a2.300 2.300 0 0 0 2 3.500h10.800a2.300 2.300 0 0 0 2-3.500L14 8.700V2.500"/><path d="M8.600 14.200h6.800l2.400 4.300a.800.800 0 0 1-.700 1.200H6.900a.800.800 0 0 1-.700-1.200Z"/>',
 alert:'<path fill-rule="evenodd" d="M13.300 3.100a1.500 1.500 0 0 0-2.600 0L1.700 18.800A1.500 1.500 0 0 0 3 21h18a1.500 1.500 0 0 0 1.300-2.200ZM10.900 8.600h2.200v6h-2.200Zm0 7.600h2.200v2.200h-2.200Z"/>',
 pulse:'<path class="l" d="M2 12h4.500l2.500-7 5 15 2.800-8H22"/>',
 help:'<circle class="l" cx="12" cy="12" r="9.500"/><path class="l" d="M9.300 9.200a2.800 2.800 0 1 1 4 2.600c-.8.4-1.300 1-1.3 1.900v.6M12 17.600v.1"/>',
 folder:'<path d="M2 5.500a1.500 1.500 0 0 1 1.500-1.500h5.300l2.300 2.600h9.400A1.500 1.500 0 0 1 22 8.100V18.500a1.500 1.500 0 0 1-1.500 1.500h-17A1.500 1.500 0 0 1 2 18.500Z"/>'};
const icon=n=>`<svg class="ic" viewBox="0 0 24 24" aria-hidden="true">${IC[n]}</svg>`,chev='<svg class="chev" viewBox="0 0 18 11" aria-hidden="true"><path d="m1.500 1.500 7.500 7.500 7.500-7.500"/></svg>';

/* ---------- controls ---------- */
let menuEl=null,menuFor=null;
function closeMenu(){if(!menuEl)return;menuEl.remove();menuFor?.setAttribute('aria-expanded','false');menuEl=menuFor=null}
function openMenu(a,opts,cur,cb){if(menuFor===a)return closeMenu();closeMenu();const m=menuEl=el('div','menu');menuFor=a;a.setAttribute('aria-expanded','true');m.setAttribute('role','listbox');
 opts.forEach(o=>{const b=el('button','',o);b.setAttribute('role','option');b.setAttribute('aria-selected',o===cur);b.onclick=()=>{closeMenu();a.focus({preventScroll:true});cb(o)};m.append(b)});document.body.append(m);
 const r=a.getBoundingClientRect(),w=Math.max(r.width,190);m.style.width=w+'px';const h=m.offsetHeight,up=r.bottom+h+8>innerHeight&&r.top>h+8;m.style.cssText+=`;left:${Math.max(8,Math.min(r.left,innerWidth-w-8))}px;top:${up?r.top-h-6:Math.max(8,Math.min(r.bottom+6,innerHeight-h-8))}px;--o:50% ${up?100:0}%`;
 (m.querySelector('[aria-selected=true]')||m.firstChild).focus();
 m.onkeydown=e=>{const n={ArrowDown:'nextElementSibling',ArrowUp:'previousElementSibling'}[e.key];if(n){e.preventDefault();document.activeElement[n]?.focus()}if(e.key==='Escape'){e.stopPropagation();closeMenu();a.focus()}}}
addEventListener('pointerdown',e=>{if(menuEl&&!menuEl.contains(e.target)&&!menuFor.contains(e.target))closeMenu()});
function control(r){const c=choices(r),v=V[r.k],box=el('div','ctl');
 if(r.a){box.append(...(r.k==='shader_unused'?tidy():wipe()));return box}
 if(r.mode&&HOST.modes[r.mode]&&v==='Off'){box.append(...files(r));return box}
 if(r.hex){box.append(hex(r));return box}
 if(why(r)){box.append(el('span','none',isNew(r)?'Not built yet':v));return box}
 if(r.k==='upscaler_mode'){const up=UP.upscaler_mode.filter(o=>c.includes(o)),w=el('div','sl'),name=o=>`${o} (${SCALE[o]}% render)`,i=el('input'),o=el('output','',v);i.type='range';i.min=0;i.max=up.length-1;i.value=up.indexOf(v);i.style.setProperty('--n',up.length-1);i.setAttribute('aria-label',r.l);
  const f=()=>{i.style.setProperty('--f',i.value/i.max*100+'%');o.textContent=SCALE[up[i.value]]+'%';i.setAttribute('aria-valuetext',name(up[i.value]))};f();i.oninput=()=>{f();V[r.k]=up[i.value];V.picture_preset='Custom';if(at!==r.k)pickRow(r.k);info();bar();const row=i.closest('.row');row.classList.toggle('mod',V[r.k]!==saved[r.k]);row.querySelector('.nm small').textContent=name(V[r.k])};i.onchange=after;w.append(o,i);box.append(w);return box}
 if(c.length===2&&/^(Off|Hidden)$/.test(c[0])&&/^(On|Shown|2x)$/.test(c[1])){const b=el('button','sw');b.setAttribute('role','switch');b.setAttribute('aria-label',r.l);b.setAttribute('aria-checked',v===c[1]);b.onclick=()=>put(r.k,V[r.k]===c[1]?c[0]:c[1]);box.append(b)}
 else if(r.addon||r.k==='picture_preset'||r.k==='ares'||r.k==='texture_detail'||c.length<5&&c.join('').length<27){const s=el('div','seg');s.setAttribute('role','radiogroup');s.setAttribute('aria-label',r.l);c.forEach(o=>{const a=addonOf(r,o),b=el('button','',{'Max (highest quality)':'Max','Ultra performance':r.k==='picture_preset'?'Ultra perf':o,'Mock ray tracing':'Mock RT'}[o]||o);b.title=o;b.setAttribute('role','radio');b.setAttribute('aria-checked',c.length===1||o===(ask?.k===r.k?ask.o:v));b.onclick=()=>put(r.k,o);if(a&&!a.native()){b.insertAdjacentHTML('beforeend',`<sup>*</sup><span class="tip" role="tooltip">${tip(a)}</span>`);b.classList.add('starred');hint(b,b.querySelector('.tip'),()=>ask?.k===r.k)}s.append(b)});box.append(s)}
 else if(c.length>4&&c.every((o,i)=>/^[-+]?[\d.]/.test(o)||i===0||/^(Unlimited|None)$/.test(o))&&!/×|:/.test(c.join(''))){const w=el('div','sl'),o=el('output','',v),i=el('input');i.type='range';i.min=0;i.max=c.length-1;i.style.setProperty('--n',Math.min(c.length-1,20));i.value=c.indexOf(v);i.setAttribute('aria-label',r.l);i.setAttribute('aria-valuetext',v);
  const f=()=>i.style.setProperty('--f',i.value/i.max*100+'%');f();i.oninput=()=>{o.textContent=c[i.value];i.setAttribute('aria-valuetext',c[i.value]);f();V[r.k]=c[i.value];if(at!==r.k)pickRow(r.k);info();bar();i.closest('.row').classList.toggle('mod',V[r.k]!==saved[r.k])};i.onchange=after;w.append(o,i);box.append(w)}
 else{const b=el('button','pick',`<span>${v}</span>${chev}`);b.setAttribute('aria-haspopup','listbox');b.setAttribute('aria-expanded','false');b.setAttribute('aria-label',`${r.l}: ${v}`);b.onclick=()=>openMenu(b,c,v,o=>put(r.k,o));box.append(b)}
 return box}
const isNew=r=>r.x==='new';
function rowEl(r){const d=el('div','row'+(r.k===at?' at':'')+(V[r.k]!==saved[r.k]?' mod':'')+(why(r)?' dim':''));d.dataset.k=r.k;const nm=el('div','nm',`<span>${r.l}</span>`),c=control(r),b=badge(r);
 if(r.k==='upscaler_mode')nm.append(el('small','',`${V[r.k]} (${SCALE[V[r.k]]??'?'}% render)`));
 if(r.k==='texture_detail')nm.append(el('small','','Card memory use'),el('span','meter',`<u style="width:${35+part(r.k,V[r.k])*65}%"></u>`));
 if(r.k==='upscaler_sharpening')nm.append(el('small','',`${nv()?V.sharpener:'RCAS'} sharpener`));
 if(b)c.prepend(b);d.append(nm,c);if(ask?.k===r.k)d.append(asking(r));else if(r.k==='dlss_fg_model'&&!ownFrames()){const n=el('div','ask');n.append(el('p','plain',SAME));d.append(n)}
 d.onpointerenter=e=>e.pointerType==='mouse'&&!menuEl&&!e.buttons&&pickRow(r.k);d.onfocusin=()=>pickRow(r.k);d.onpointerdown=()=>pickRow(r.k);return d}
function pickRow(k){if(at===k)return;at=k;document.querySelectorAll('.row').forEach(x=>x.classList.toggle('at',x.dataset.k===k));info()}
function list(keep){const L=$('#list'),top=keep?L.scrollTop:0,foc=document.activeElement?.closest?.('.row')?.dataset.k,fi=foc&&[...document.activeElement.closest('.ctl')?.querySelectorAll('button,input')??[]].indexOf(document.activeElement);L.innerHTML='';
 const put_=(t,rs,warn)=>{const g=el('div','glass card',`<h3>${t}</h3>`);if(warn){const w=el('div','warn',icon('alert')+`<p>${warn}</p>`);w.setAttribute('role','note');g.append(w)}rs.forEach(r=>g.append(rowEl(r)));L.append(g)};
 if(query){const q=query.toLowerCase(),hit={};let n=0;Object.values(S).filter(r=>shows(r)&&!away(r)&&(r.l+' '+r.t+' '+r.tab).toLowerCase().includes(q)).sort((a,b)=>b.l.toLowerCase().includes(q)-a.l.toLowerCase().includes(q)).forEach(r=>{(hit[r.tab]??=[]).push(r);n++});
  if(!n)L.append(el('p','note','No setting matches that. Try a word like shadows, memory or trigger.'));for(const t in hit)put_(t,hit[t])}
 else{let hid=0;TABS.find(t=>t[0]===tab)[1].forEach(([g,,rs,warn])=>{const ok=rs.filter(shows);hid+=rs.length-ok.length;if(ok.some(r=>!away(r)))put_(g,ok.filter(r=>!away(r)),warn)});
  if(hid){const p=el('p','note',`${hid} settings here are for other makers' cards. `),b=el('button','','Change your card');b.onclick=()=>go('card');p.append(b);L.append(p)}}
 L.scrollTop=top;if(foc&&fi>=0)L.querySelector(`[data-k="${foc}"]`)?.querySelectorAll('.ctl button,.ctl input')[fi]?.focus({preventScroll:true})}
function info(){const r=S[at],I=$('#info'),A=el('div');I.innerHTML='';A.append(el('h2','',r.l),el('p','',r.t));I.append(A);
 const f=el('div','facts');if(why(r))f.append(el('span','',why(r)));
 if(r.k==='rage_mode'&&V.rage_mode==='On'&&!why(r)){const l=rageLess(),u=el('ul','parts');u.setAttribute('aria-label','What Rage Mode does');rageOn().forEach((p,i)=>u.append(((t,no)=>el('li',no?'no':'',no?`<s>${t}</s> Left out since a crash`:t))(p.l+(p.d==='On'?'':': '+V[p.k]),i<l)));A.append(u)}
 if(V[r.k]!==r.d&&!why(r)){const b=el('button','lnk',`Back to ${r.d}`);b.onclick=()=>put(r.k,r.d);f.append(b)}if(f.children.length)A.append(f);
 if(r.i){const c=el('div','cost'),w=['no effect','small effect','medium effect','big effect'];['Graphics card','Processor','Card memory','PC memory'].forEach((n,i)=>{const m=el('i','',[1,2,3].map(x=>`<b class="${x<=r.i[i]?'f':''}"></b>`).join(''));m.setAttribute('role','img');m.setAttribute('aria-label',w[r.i[i]]);m.title=w[r.i[i]];c.append(el('span','',n),m)});I.append(c)}}
const TI={Picture:'picture',Lighting:'bulb',Effects:'spark',Memory:'chip',Frames:'watch',Display:'screen',Sound:'speaker',Game:'play','Mouse & keys':'mouse',Controller:'pad',Stats:'bars',Mars:'planet',Advanced:'sliders',Experimental:'flask'};
const TL={Lighting:'Lighting & Ray Tracing',Memory:'Memory & Cache',Frames:'Frames & Generation',Sound:'Audio',Advanced:'Advanced Fixes'};
function summary(t){const rs=TABS.find(x=>x[0]===t)[1].flatMap(g=>g[2]).filter(r=>shows(r)&&!away(r)),changed=rs.filter(r=>r.s&&V[r.k]!==saved[r.k]).length;
 if(changed)return`● ${changed} changed`;
 if(t==='Lighting')return V.ray_tracing==='Off'?`Ray tracing off, Ares ${V.ares}`:'Ray tracing on';
 if(t==='Memory')return`Rage Mode: ${V.rage_mode}`;
 if(t==='Frames')return num(V.frame_rate)?`${V.frame_rate} FPS limit`:`${V.frame_rate} frame limit`;
 if(t==='Game')return`Version: ${V.console}`;
 return`${rs.length} options`}
function rail(){document.querySelectorAll('#tabs button').forEach(b=>{b.querySelector('small').textContent=summary(b.dataset.t);b.setAttribute('aria-selected',!query&&b.dataset.t===tab)})}
function tabsDraw(){const T=$('#tabs');T.innerHTML='';TABS.forEach(([t])=>{const b=el('button','',`<em>${icon(TI[t])}</em><span><b>${(TL[t]||t).replace('&','&amp;')}</b><small></small></span><i></i>`);b.dataset.t=t;b.setAttribute('role','tab');b.onclick=()=>setTab(t);T.append(b)});rail()}
function setTab(t){query='';$('#q').value='';tab=t;at=TABS.find(x=>x[0]===t)[1].flatMap(g=>g[2]).find(shows).k;rail();$(`#tabs [data-t="${t}"]`)?.scrollIntoView({block:'nearest',inline:'nearest'});list();info()}

/* ---------- the right column ---------- */
const own=()=>card.maker===MINE.maker&&card.small===MINE.small&&card.fam===MINE.fam&&HOST.card;
const cardName=()=>own()?HOST.card.name.replace(/^(AMD|NVIDIA|Intel\(R\)|Intel) /,''):`${card.maker} ${card.fam}`;
const gb=()=>own()?`${Math.round(HOST.card.mb/1024)} GB`:card.small?'8 GB or less':'over 8 GB';
function side(){const g=load(0);$('#gauge').innerHTML=`<h3>Impact estimate</h3><div class="gauge"><div class="ring" style="--p:${Math.round(g*100)}%" role="img" aria-label="Graphics card load: ${word(g)}"><div><span>GPU load</span><b>${word(g)}</b></div></div><div class="legend">${[2,1,3].map(j=>`<div>${PARTS[j]}<b>${word(load(j))}</b></div>`).join('')}</div></div><p class="fine">A rough guide from your settings, not a measured frame rate.</p>`;
 const H=$('#hw');
 H.innerHTML=`<h4></h4><div class="body">${board(card.maker)}${die(card.fam)}<p></p></div><div class="tip2"></div>`;
 H.querySelector('h4').textContent=`${cardName()} • ${card.fam}`;
 H.querySelector('p').textContent=`Card memory: ${gb()}. ${card.fam==='Polaris 20'?'Mars cannot start on this card yet.':card.small?'Textures that do not fit move to PC memory.':'Full-size textures fit.'}`;
 H.querySelector('.tip2').textContent=V.ray_tracing==='Off'?`Ray tracing is off. Ares: ${V.ares}.`:'Ray tracing is on. It costs the most frames.';
 $('#gpu').textContent=`GPU: ${cardName()} • ${gb()}`}

/* ---------- performance page ---------- */
function jump(k){go('settings');setTab(S[k].tab);pickRow(k);$(`#list [data-k="${k}"]`)?.scrollIntoView({block:'center'})}
function perf(){const B=$('#perfbox');B.innerHTML='<p class="lead">What your settings ask of this PC. These are rough guides, not measurements.</p>';
 B.append(el('div','loads',PARTS.map((n,j)=>`<div class="glass"><span>${n}</span><b>${word(load(j))}</b><span class="meter"><u style="width:${Math.round(load(j)*100)}%"></u></span></div>`).join('')));
 B.append(el('p','lead','Biggest costs right now'));const box=el('div','wrap costs');
 Object.keys(UP).filter(k=>S[k]&&shows(S[k])&&!away(S[k])).map(k=>[k,(S[k].i?.[0]||0)*part(k,used(k))]).filter(x=>x[1]>0).sort((a,b)=>b[1]-a[1]).slice(0,5).forEach(([k])=>{const d=el('div','glass sv','<div><b></b><span></span></div>'),b=el('button','btn','Change');d.querySelector('b').textContent=S[k].l;d.querySelector('span').textContent=V[k];b.onclick=()=>jump(k);d.append(b);box.append(d)});
 if(!box.children.length)box.append(el('p','lead','Nothing on your settings stands out.'));B.append(box);
 B.append(el('div','glass sv',`${icon('pulse')}<div><b>Measure it in the game</b><span>F3 shows the frame rate and timings while you play. On an RX 6900 XT at 2560 × 1440, Ares Performance, Balanced and Quality took about 0.8, 1.1 and 2 ms a frame.</span></div>`))}

function bar(){const c=Object.keys(V).filter(k=>V[k]!==saved[k]&&S[k].s&&k!=='picture_preset'),b=$('#save'),n=c.length+(JSON.stringify(card)!==JSON.stringify(savedCard)?1:0);b.classList.toggle('on',n>0&&page!=='home');b.firstChild.textContent=`${n} ${n===1?'change':'changes'}`;
 $('#undo').textContent=n?`Undo All (${n} changed)`:'Undo All';$('#undo').disabled=$('#keep').disabled=!n;$('#load').hidden=!preset();rail();side();if(page==='perf')perf()}
/* One preset of the person's own, kept by the page itself */
const preset=()=>{try{return JSON.parse(localStorage.getItem('mars-preset'))}catch{return null}};
$('#preset').onclick=()=>{try{localStorage.setItem('mars-preset',JSON.stringify(Object.fromEntries(Object.values(S).filter(r=>r.s&&!r.no&&!why(r)).map(r=>[r.k,V[r.k]]))));bar();say('Preset saved')}catch{say('The preset could not be saved')}};
$('#load').onclick=()=>{const p=preset();if(!p)return;for(const k in p)if(S[k]?.c.includes(p[k])&&!why(S[k])&&!locked(S[k],p[k]))V[k]=p[k];modes();after();say('Preset loaded. Press Apply Changes.')};
$('#undo').onclick=()=>{Object.assign(V,saved);card={...savedCard};if(page==='card')cards();after()};/* Only what changed goes to the files. `before`: what they had, for when they cannot be written. */
let before;
function store(){before=[saved,savedCard];const L=Object.values(S).filter(r=>r.s&&V[r.k]!==saved[r.k]&&!r.no).map(r=>`${r.s}=${r.v[r.c.indexOf(V[r.k])]}`);if(JSON.stringify(card)!==JSON.stringify(savedCard))L.push(`p:card=${card.maker}/${card.fam}/${card.small?8:16}`);if(L.some(l=>l.startsWith('p:rage_')))HOST.rage.less=0;saved={...V};savedCard={...card};bar();if(L.length)tell('set',...L);return L.length}
$('#keep').onclick=()=>{store();after();say('Saved')};
let sayT;function say(t){const s=$('#say');s.textContent=t;s.classList.add('on');clearTimeout(sayT);sayT=setTimeout(()=>s.classList.remove('on'),Math.max(1800,t.length*60))}

/* ---------- shader cache ---------- */
const size=b=>b>=1e9?(b/1e9).toFixed(1)+' GB':b>=1e6?Math.round(b/1e6)+' MB':b>0?'Under 1 MB':'';
let sure=false,wiping=false,sureTidy=false,tidying=false;
const WARM={cold:'Cold',partly:'Partly warmed',fully:'Fully warmed'};
function wipe(){const b=(t,c,f)=>{const x=el('button','btn'+c,t);x.onclick=f;return x},show=s=>{sure=s;list(true);$('[data-k=shader_cache] .btn')?.focus({preventScroll:true})};
 if(wiping)return[el('span','none','Deleting')];if(HOST.cache==null)return[el('span','none','Checking')];if(!HOST.cache)return[el('span','none','Cold')];
 const all=size(HOST.cache)+(WARM[HOST.warm]?`, ${WARM[HOST.warm].toLowerCase()}`:'');
 return sure?[b('Keep','',()=>show(false)),b(`Delete ${size(HOST.cache)}`,' go',()=>{sure=false;wiping=true;list(true);tell('wipe')})]:[el('span','none',all),b('Delete','',()=>show(true))]}
/* Only what nothing uses any more (`cache.rs`); null: not known yet. */
function tidy(){const b=(t,c,f)=>{const x=el('button','btn'+c,t);x.onclick=f;return x},show=s=>{sureTidy=s;list(true);$('[data-k=shader_unused] .btn')?.focus({preventScroll:true})};
 if(tidying)return[el('span','none','Deleting')];if(HOST.unused==null)return[el('span','none','Checking')];if(!HOST.unused)return[el('span','none','Nothing to delete')];
 const n=size(HOST.unused);return sureTidy?[b('Keep','',()=>show(false)),b(`Delete ${n}`,' go',()=>{sureTidy=false;tidying=true;list(true);tell('tidy')})]:[el('span','none',`Frees ${n[0].toLowerCase()+n.slice(1)}`),b('Delete','',()=>show(true))]}

/* ---------- other ways to draw ---------- */
let getting='';
/* In place of the switch until the mode's files are there */
function files(r){const n=size(HOST.modes[r.mode]);if(getting===r.mode)return[el('span','none',`Getting ${n}`)];
 const b=el('button','btn','Get files');b.disabled=!!getting;b.onclick=()=>{getting=r.mode;list(true);tell('get',r.mode)};return[el('span','none',`${n} download`),b]}
function hex(r){const i=el('input','hex'),was=()=>r.v[r.c.indexOf(V[r.k])];Object.assign(i,{type:'text',maxLength:4,spellcheck:false,value:was(),placeholder:'Real'});i.setAttribute('aria-label',r.l);
 i.onkeydown=e=>{if(e.key==='Enter')i.blur()};i.onchange=()=>{const x=i.value.trim().toLowerCase();if(!/^([0-9a-f]{4})?$/.test(x)){i.value=was();return say('A card number is four characters, 0 to 9 and a to f')}
  let n=r.v.indexOf(x);if(n<0){n=r.v.push(x)-1;r.c=[...r.c,x]}put(r.k,r.c[n])};return i}
const NAME={vulkan:'Vulkan mode',warp:'CPU emulation'};
/* `why`: what this PC lacks for a mode that is on */
function refuse(mode,why){const d=$('#ask');d.innerHTML='';d.append(el('h2','',`${NAME[mode]} can't run on this PC`));const p=el('p');p.textContent=why;d.append(p);const o=el('button','btn go','Turn it off'),k=el('button','btn','Leave it on');
 o.onclick=()=>{d.close();put(MODES.find(r=>r.mode===mode).k,'Off');if(page==='home')store()};k.onclick=()=>d.close();const f=el('div');f.append(k,o);d.append(f);d.showModal();o.focus()}

/* The game's card check, before anybody presses Play: `HOST.lacks` says what this PC's card has not got. */
function cannot(){const d=$('#ask');d.innerHTML='';d.append(el('h2','',"The game can't run on this card"));for(const t of [`${HOST.lacks}.`,'The game draws with these, and no setting replaces them. A newer driver helps only if the card itself has them.']){const p=el('p');p.textContent=t;d.append(p)}
 const k=el('button','btn go','Close');k.onclick=()=>d.close();const f=el('div');f.append(k);d.append(f);d.showModal();k.focus()}

/* ---------- play ---------- */
const TILES=[['Frame Generation','bolt','frame_generation'],['Textures','cube','texture_detail']];
function dock(){const D=$('#dock'),f=[...D.querySelectorAll('button')].indexOf(document.activeElement);D.innerHTML='';
 const p=el('button','play','<em><svg viewBox="0 0 50 56" aria-hidden="true"><path d="M1 6.500v43a5 5 0 0 0 7.500 4.300l37-21.500a5 5 0 0 0 0-8.600l-37-21.500A5 5 0 0 0 1 6.500Z"/></svg></em><span><b>Play</b><i></i></span>');p.querySelector('i').textContent={vulkan:'Vulkan mode',warp:'CPU mode'}[V.graphics_mode]||(HOST.lacks?'Not on this card':HOST.player);p.onclick=()=>{if(HOST.lacks&&!NAME[V.graphics_mode])return cannot();store();tell('play');say(window.HOST?'Starting the game':'This is a preview, so the game stays closed')};
 const g=el('div','start'),R=S.rage_mode,ro=V.rage_mode==='On',rb=el('button','glass rage',`<em>${icon('flame')}</em><span><small>Rage Mode</small><b>${R.no?'Needs 10 GB':rageSays()}</b></span><i class="sw${ro?' on':''}"></i>`);rb.setAttribute('role','switch');rb.setAttribute('aria-checked',ro);rb.title=R.no||R.t;rb.disabled=!!R.no;rb.onclick=()=>{put('rage_mode',ro?'Off':'On');store();after()};g.append(p,rb);D.append(g);
 TILES.forEach(([n,ic,k])=>{const c=choices(S[k]),x=V[k],v=k==='picture_preset'?x.replace(' (highest quality)',''):x+(k==='frame_rate'&&num(x)?' FPS':''),on=x!=='Off',two=c.length===2&&c[0]==='Off',set=o=>{put(k,o);store();after()};
  const b=el('button','glass tile',`<em>${icon(ic)}</em><span>${n}</span><b>${v}</b>${k==='ray_tracing'?`<i class="lamp${on?' on':''}"></i>`:two?`<i class="sw${on?' on':''}"></i>`:chev}`);
  if(two){b.setAttribute('role','switch');b.setAttribute('aria-checked',on);b.onclick=()=>set(on?c[0]:c[1])}else{b.setAttribute('aria-haspopup','listbox');b.setAttribute('aria-expanded','false');b.onclick=()=>openMenu(b,c,x,set)}D.append(b)});if(f>=0)D.querySelectorAll('button')[f]?.focus({preventScroll:true})}

/* ---------- help: what every setting does, from the same data as Settings ---------- */
function help(){const G=$('#guide'),J=$('#jump'),put=(e,t)=>(e.textContent=t,e);TABS.forEach(([t,groups])=>{const h=el('h2','',icon(TI[t])+'<span></span>');put(h.lastChild,t);G.append(h);
 const j=put(el('button','btn'),t);j.onclick=()=>h.scrollIntoView({behavior:still?'auto':'smooth'});J.append(j);
 groups.forEach(([g,gx,rows])=>{const L=rows.filter(r=>!r.hide);if(!L.length)return;G.append(put(el('h3'),g));const box=el('div','glass');L.forEach(r=>{const d=el('div','item','<b></b><div><p></p><small></small></div>'),only=[r.x,r.tag,gx].includes('nv')?'NVIDIA cards only. ':r.x==='amd'?'AMD cards only. ':'';
  put(d.querySelector('b'),r.l);put(d.querySelector('p'),r.t);if(r.addon){const m=Object.values(r.addon).flatMap(a=>ADDON[a].points);d.querySelector('p').after(el('ul','more',m.map(t=>`<li>${t}</li>`).join('')))}put(d.querySelector('small'),only+(why(r)||(r.c.length>9?`${r.c.length} choices, from ${r.c[0]} to ${r.c[r.c.length-1]}.`:`Choices: ${r.c.join(', ')}.`)+` Usual: ${r.d}.`));box.append(d)});G.append(box)})});hand()}
/* Which files go where, for whoever places an add-on's files by hand. */
const HAND=[
 ['FSR 4 (NoExcuse-FG)','noexcuse-fg','You don\'t need to do this: picking FSR 4 and pressing Yes downloads it and sets it up. To place the files yourself instead:',[
  'Get noexcuse-fg-v1.8.0-preview.1-release.zip from github.com/versodv/noexcuse-fg/releases. Extract everything in it into the folder, so that setup_shaders.bat and tools_bin sit directly inside.',
  'Get FidelityFX SDK 2.4.0 from github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases. From its Kits\\FidelityFX\\signedbin folder, copy amd_fidelityfx_loader_dx12.dll and amd_fidelityfx_upscaler_dx12.dll into the folder.',
  'From the same signedbin folder, copy amd_fidelityfx_framegeneration_dx12.dll somewhere else, rename that copy to fsr402_core.dll, then put it in the folder. The add-on has its own file with AMD\'s name: do not replace it.',
  'Double-click setup_shaders.bat and wait until it says it is done.',
  'Start Mars again and pick FSR 4.']],
 ['OptiScaler','optiscaler','You don\'t need to do this: saying Yes to a choice that needs it downloads and unpacks it. To place the files yourself instead:',[
  'Get the newest release from github.com/optiscaler/OptiScaler/releases. It is a .7z file, which 7-Zip opens.',
  'Extract everything in it into the folder, so that OptiScaler.dll and OptiScaler.ini sit directly inside.',
  'Start Mars again, turn on OptiScaler in Settings and press Save. In the game, Insert opens its menu.']]];
function hand(){const G=$('#guide'),h=el('h2','',icon('folder')+'<span>Add-on files</span>'),j=el('button','btn'),box=el('div','glass');j.textContent='Add-on files';j.onclick=()=>h.scrollIntoView({behavior:still?'auto':'smooth'});$('#jump').append(j);
 HAND.forEach(([name,folder,lead,steps])=>{const d=el('div','item','<b></b><div><p></p><ol class="more"></ol><small></small></div>');d.querySelector('b').textContent=name;d.querySelector('p').textContent=lead;d.querySelector('ol').innerHTML=steps.map(t=>`<li>${t}</li>`).join('');d.querySelector('small').textContent=`Folder: ${HOST.home?HOST.home+'\\'+folder:'the '+folder+' folder in Mars\'s home folder'}`;box.append(d)});G.append(h,box)}

/* ---------- graphics card ---------- */
const FAM={AMD:[['RDNA 4','RX 9000 cards'],['RDNA 3','RX 7000 cards'],['RDNA 2','RX 6000 cards'],['Polaris 20','RX 570 and RX 580']],
 NVIDIA:[['Blackwell','RTX 50 cards'],['Ada Lovelace','RTX 40 cards'],['Ampere','RTX 30 cards'],['Turing','RTX 20 cards']],Intel:[['Battlemage','Arc B cards'],['Alchemist','Arc A cards']]};
/* The biggest chip of each architecture. g: engine blocks across and down, u: units across and down in each, m: memory channels, k: where its fast memory sits */
const DIE={'RDNA 4':{g:[2,2],u:[8,2],m:8,k:'side'},'RDNA 3':{g:[2,3],u:[8,2],m:12,k:'chips'},'RDNA 2':{g:[2,2],u:[10,2],m:8,k:'side'},'Polaris 20':{g:[2,2],u:[3,3],m:8},
 Blackwell:{g:[6,2],u:[4,4],m:16,k:'mid',l:15},'Ada Lovelace':{g:[6,2],u:[3,4],m:12,k:'mid',l:15},Ampere:{g:[4,2],n:7,u:[4,3],m:12,k:'mid',l:8},Turing:{g:[3,2],u:[4,3],m:12,k:'mid',l:8},Battlemage:{g:[5,1],u:[1,4],m:6,k:'mid',l:18},Alchemist:{g:[4,2],u:[2,2],m:8,k:'mid',l:15}};
function die(f){const d=DIE[f],W=150,H=104;let s='',x0=16,x1=W-16;const R=(x,y,w,h,c)=>s+=`<rect class="${c}" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}" rx="${Math.min(1.4,w/3,h/3).toFixed(1)}"/>`;
 if(d.k==='chips'){for(let i=0;i<3;i++)for(const r of[0,1]){const h=30,y=2+i*35,x=r?W-27:3;R(x,y,24,h,'b');R(x+(r?3:8),y+4,13,h-8,'k');for(const j of[0,1])R(r?x+18:x+2.500,y+4+j*11.500,3.500,10,'p')}x0=33;x1=W-33;R(30,2,W-60,H-4,'b')}
 else{const n=d.m/2,h=(H-18-(n-1)*3)/n;R(2,2,W-4,H-4,'b');for(let i=0;i<n;i++){R(6,9+i*(h+3),5,h,'p');R(W-11,9+i*(h+3),5,h,'p')}if(d.k==='side'){R(x0,9,9,H-18,'k');R(x1-9,9,9,H-18,'k');x0+=13;x1-=13}}
 const[gx,gy]=d.g,[ux,uy]=d.u,G=3,l=d.l||6,cut=gy===2?1:gy===1?1:0,bh=(H-18-l-G*gy)/gy,bw=(x1-x0-G*(gx-1))/gx;let y=9,left=d.n||gx*gy;
 for(let j=0;j<=gy;j++){if(j===cut){R(x0,y,x1-x0,l,d.k==='mid'?'k':'c');y+=l+G;if(j===gy)break}if(j===gy)break;for(let i=0;i<gx&&left;i++,left--){const x=x0+i*(bw+G);R(x,y,bw,bh,'e');const cw=(bw-2-(ux-1)*1.100)/ux,ch=(bh-2-(uy-1)*1.100)/uy;for(let a=0;a<ux;a++)for(let b=0;b<uy;b++)R(x+1+a*(cw+1.100),y+1+b*(ch+1.100),cw,ch,'u')}y+=bh+G}
 return`<svg class="die" viewBox="0 0 ${W} ${H}" aria-hidden="true">${s}</svg>`}
function board(m){const c=m==='AMD'?[60,154,248]:[80,228],r=m==='AMD'?35:40,fan=x=>`<g transform="translate(${x} 58)"><circle class="w" r="${r}"/><g class="spin"><g transform="scale(${(r/36).toFixed(2)})">${[...Array(9)].map((_,i)=>`<path class="bl" d="M-2-9C5-13 13-20 11-31 5-34-3-34-9-32-3-26-4-17-7-8Z" transform="rotate(${i*40})"/>`).join('')}</g></g><circle class="hub" r="${(r*.27).toFixed(1)}"/></g>`;
 return`<svg class="gp" viewBox="0 0 316 124" aria-hidden="true"><path class="br" d="M8 2h6v118H8zM0 2h9v6H0z"/><path class="pc" d="M46 103h22v10H46zM72 103h72v10H72z"/><path class="sh" d="M16 14H296a13 13 0 0 1 13 13V90a13 13 0 0 1-13 13H16Z"/><path class="hi" d="M20 18.500H295a9.500 9.500 0 0 1 9.500 9.500"/>${c.map(fan).join('')}${m==='AMD'?'<path class="st" d="M24 98H290"/>':m==='NVIDIA'?'<path class="st" d="M130 19 154 58 130 98M178 19 154 58 178 98"/>':'<path class="st" d="M154 24V93M24 98H290"/>'}</svg>`}
function profile(){const s=card.small,old=card.fam==='Polaris 20';
 Object.assign(V,{upscaler:nv()?'DLSS':'FSR',upscaler_mode:old?'Balanced':'Quality',ray_tracing:s?'Off':'Ray tracing',texture_detail:s?'1 level down':'Full',rrb:s?'On':'Off',console:s?'Series S':'Auto',ram_trim:s?'Soft':'Driver cache',frame_generator:ownFrames()?'DLSS':'FSR',frame_generation:'Off',distant_rt_shadows:s?'Off':'On',picture_preset:'Custom'});
 if(JSON.stringify(card)===JSON.stringify(savedCard))Object.assign(V,saved);if(!shows(S[at]))at='picture_preset';cards();after()}
function cards(){const c=$('#card');
 const radio=(box,items)=>{const B=$(box),h=B.contains(document.activeElement)?document.activeElement.dataset.id:0;B.innerHTML='';items.forEach(([id,cls,html,on,f])=>{const b=el('button',cls,html);b.setAttribute('role','radio');b.setAttribute('aria-checked',on);b.dataset.id=id;b.onclick=f;B.append(b)});if(h)B.querySelector(`[data-id="${h}"]`)?.focus({preventScroll:true})};
 const M=$('#makers');if(!M.children.length)radio('#makers',Object.keys(FAM).map(k=>[k,'glass maker',board(k)+`<b>${k}</b>`,false,()=>{if(card.maker!==k){card={maker:k,small:false,fam:FAM[k][k==='AMD'?2:0][0]};profile()}}]));
 [...M.children].forEach(b=>{b.setAttribute('aria-checked',b.dataset.id===card.maker)});
 const chips=n=>`<span class="chips">${[...Array(8)].map((_,i)=>`<i class="${i<n?'f':''}"></i>`).join('')}</span>`;
 radio('#size',[['big','opt mem',`<div><b>${card.maker}</b><span>More than 8 GB</span></div>${chips(8)}`,!card.small,()=>{card.small=false;if(card.fam==='Polaris 20')card.fam='RDNA 2';profile()}],['small','opt mem',`<div><b>${card.maker} 8 GB</b><span>8 GB or less</span></div>${chips(4)}`,card.small,()=>{card.small=true;profile()}]]);
 radio('#fam',FAM[card.maker].map(([f,s])=>[f,'opt',`${die(f)}<div><b>${f}</b><span>${s}</span></div>`,card.fam===f,()=>{card.fam=f;if(f==='Polaris 20')card.small=true;profile()}]));
 const same=card.maker===MINE.maker&&card.small===MINE.small&&card.fam===MINE.fam,I=$('#mine');I.innerHTML=`${icon('chip')}<div><span>Found in this PC</span><b></b></div>`;I.querySelector('b').textContent=HOST.card?`${HOST.card.name.replace(/^(AMD|NVIDIA|Intel\(R\)|Intel) /,'')}, ${Math.round(HOST.card.mb/1024)} GB`:'No card found';
 if(same)I.append(el('span','ok','<i class="lamp on"></i>In use'));else{const b=el('button','btn','Use this card');b.onclick=()=>{card={...MINE};profile()};I.append(b)}}
function sets(){const old=card.fam==='Polaris 20',v=[['grow','Upscaler',`${V.upscaler} ${V.upscaler_mode}`],['bulb','Lighting',V.ray_tracing],['cube','Textures',V.texture_detail],['pad','Game version',V.console==='Auto'?`Auto (${HOST.card?.small?'Series S':'Series X'})`:V.console],['chip','When memory is full',V.rrb==='On'?'Uses PC memory':'Stays on the card'],['bolt','Frame generation',V.frame_generation==='Off'?`Off, up to ${most()}`:V.frame_generation]];
 $('#sets').innerHTML=v.map(x=>`<div>${icon(x[0])}<p style="all:unset"><span>${x[1]}</span><b>${x[2]}</b></p></div>`).join('')+`<p>${old?'These cards can\'t run the game\'s newest drawing code or trace rays. Mars needs its own version of both, and that part isn\'t built yet.':card.small?'Set up for 8 GB. Textures that don\'t fit move to the PC\'s memory, so the card keeps its speed.':nv()?'DLSS, Reflex and Ray Reconstruction are ready in Settings.':card.maker==='Intel'?'Intel cards use AMD\'s FSR to upscale, the same as in Suspect.':'Set up for cards with more than 8 GB. You can change any of this in Settings.'}</p>`}

/* ---------- saves ---------- */
let asked=-1;
function saves(){const F=$('#found');F.innerHTML='';const box=(ok,n,t)=>{const d=el('div','glass sv'+(ok?' yes':''),`${icon('folder')}<div><b></b><span></span></div>`);d.querySelector('b').textContent=n;d.querySelector('span').textContent=t;F.append(d);return d};
 if(!HOST.found)return looking();
 if(!HOST.found.length)box(0,'No saves found','Pick the folder yourself if you have saves somewhere else.');
 HOST.found.forEach(f=>{const d=box(1,f.n,`${f.files} files, ${size(f.bytes)}, last played ${new Date(f.at*1000).toLocaleDateString(undefined,{day:'numeric',month:'short',year:'numeric'})}, in ${f.p}`),b=(t,c,fn)=>{const x=el('button','btn'+c,t);x.onclick=fn;d.append(x);return x};
  if(f.done){b('Copied','',()=>{}).disabled=true}else if(asked===f.id){d.querySelector('span').textContent='This replaces the save Mars has now. Mars makes a backup of it first.';b('Cancel','',()=>{asked=-1;saves()});b('Replace',' go',()=>copy(f))}
  else b('Copy to Mars',' go',()=>{if(HOST.save){asked=f.id;saves()}else copy(f)})})}
function copy(f){asked=-1;tell('copy',f.id);say('Copying')}
/* ---------- what the launcher answers ---------- */
window.MARS={added(n,e){fetching='';if(e){ask=null;after();say(e);return}HOST.addons[n]=true;const q=ask;ask=null;if(q)put(q.k,q.o);say(`${ADDON[n].name.replace(/^u/,'U')} is added. Press Save.`)},saved(e){if(e){[saved,savedCard]=before;after()}say(e?'Not saved. '+e:'Saved')},wiped(freed,left,e){wiping=false;HOST.cache=left;HOST.warm=null;list(true);if(left)tell('shaders');tell('unused');say(e||`Deleted ${size(freed)}. The next start makes new shaders.`)},
 unused(b){HOST.unused=b;if($('[data-k=shader_unused]'))list(true)},tidied(freed,left,e){tidying=false;HOST.unused=left;list(true);tell('shaders');say(e||(freed?`Freed ${size(freed).replace('Under','under')}. The shaders you use are still there.`:'There was nothing left to delete.'))},
 card(why){HOST.lacks=why;dock()},shaders(b,w){HOST.cache=b;HOST.warm=w;if($('[data-k=shader_cache]'))list(true)},found(l){HOST.found=l;saves()},copied(id,e){const f=HOST.found.find(x=>x.id===id);if(f&&!e){f.done=true;HOST.save=true}saves();say(e||'Copied to Mars')},say,play(e,m){NAME[m]?refuse(m,e):say(e)},
 checked(m,e,all){HOST.modes=all;list(true);if(e&&V.graphics_mode===m)refuse(m,e)},got(m,e,all){getting='';HOST.modes=all;list(true);say(e||`${NAME[m]} is ready. Turn it on.`)}};
function looking(){$('#found').innerHTML=`<div class="glass sv">${icon('folder')}<div><b>Looking for saves</b><span>Checking the folders other launchers use</span></div></div>`}
$('#again').onclick=()=>{looking();if(window.HOST)tell('look');else setTimeout(saves,900)};$('#folder').onclick=()=>{tell('folder');if(!window.HOST)say('In Mars this opens a folder window')};

/* ---------- planet and stars ---------- */
const still=matchMedia('(prefers-reduced-motion:reduce)').matches,mc=$('#mars'),MG=gl2(mc,true),lim=(a,x,b)=>Math.max(a,Math.min(b,x));let planet=null,stars=null,land=null,turn=3.12,clock=0,cam=1.15,last=0,run=0;
/* how far down the window the horizon sits */
const CAM={home:.459,settings:.93,card:.90,saves:.60,help:.93,perf:.90};
function prep(){if(!MG)return;const g=MG.g,fine=g.getExtension('EXT_color_buffer_float'),b=MG.prog(LAND),W=8192,H=1280,t=MG.target(W,H,true,fine?g.RG16F:g.RGBA8);g.enable(g.SCISSOR_TEST);for(let i=0;i<8;i++){g.scissor(i*1024,0,1024,H);MG.draw(b,W,H,{R:[W,H]});g.flush()}g.disable(g.SCISSOR_TEST);
 g.bindFramebuffer(g.FRAMEBUFFER,null);g.bindTexture(g.TEXTURE_2D,t.t);g.generateMipmap(g.TEXTURE_2D);for(const[p,v]of[[g.TEXTURE_MIN_FILTER,g.LINEAR_MIPMAP_LINEAR],[g.TEXTURE_MAG_FILTER,g.LINEAR],[g.TEXTURE_WRAP_S,g.REPEAT],[g.TEXTURE_WRAP_T,g.MIRRORED_REPEAT]])g.texParameteri(g.TEXTURE_2D,p,v);const x=g.getExtension('EXT_texture_filter_anisotropic');if(x)g.texParameterf(g.TEXTURE_2D,x.TEXTURE_MAX_ANISOTROPY_EXT,8);
 g.deleteFramebuffer(t.f);g.deleteProgram(b);land=t.t;planet=MG.prog(PLANET);last=performance.now();kick()}
function sky(){const w=innerWidth,h=innerHeight,k=Math.min(devicePixelRatio||1,1.25),t=document.createElement('canvas');t.width=w*k;t.height=h*k;const G=gl2(t);if(!G)return;G.draw(G.prog(SKY),t.width,t.height,{R:[t.width,t.height]});const c=$('#sky');c.width=t.width;c.height=t.height;c.getContext('2d').drawImage(t,0,0);G.g.getExtension('WEBGL_lose_context')?.loseContext()}
function drawMars(){const k=Math.min(devicePixelRatio||1,1),w=Math.round(innerWidth*k),h=Math.round(innerHeight*k),g=MG.g;if(mc.width!==w||mc.height!==h){mc.width=w;mc.height=h}
 g.bindFramebuffer(g.FRAMEBUFFER,null);g.disable(g.SCISSOR_TEST);g.clearColor(0,0,0,0);g.clear(g.COLOR_BUFFER_BIT);g.enable(g.BLEND);g.blendFunc(g.ONE,g.ONE);
 const n=Math.round(lim(200,innerWidth*innerHeight*.00072,1500));MG.draw(stars,w,h,{R:[w,h],t:clock,D:k*lim(.9,innerHeight/1024,1.25),N:n},n+48);
 if(planet){const R=w*1.354,y=h*(1-cam);g.blendFunc(g.ONE,g.ONE_MINUS_SRC_ALPHA);MG.draw(planet,w,h,{R:[w,h],C:[w/2,y-R*(1-.018*.42)],S:R,T:turn,A:1,U:[SUN.at[0]*k,h-SUN.at[1]*k],L:SUN.dir,Q:k*lim(.76,Math.min(innerWidth,innerHeight)/1024,1.3)})}g.disable(g.BLEND)}
function tick(ms){run=0;if(document.hidden||!MG)return;if(ms-last<30&&!still){kick();return}const dt=Math.min(.1,(ms-last)/1000);last=ms;const to=CAM[page],moving=Math.abs(cam-to)>.0006,sp=still?0:{Turning:1,Slow:.4,Still:0}[V.planet];cam=still?to:cam+(to-cam)*(1-Math.exp(-dt*4.6));turn+=dt*.013*sp;clock+=dt*(sp?1:0);drawMars();if(sp||moving)kick()}
function kick(){if(!run)run=requestAnimationFrame(tick)}document.addEventListener('visibilitychange',()=>{last=performance.now();kick()});
/* the name and the horizon keep clear of the buttons at every size */
const SUN={at:[0,0],dir:[.63,.73]};function place(){const w=innerWidth,h=innerHeight,u=lim(.76,Math.min(w,h)/1024,1.3),top=h-$('#dock').offsetHeight-30*u,y=Math.min(h*.459,top-Math.max(34,46*u));CAM.home=y/h;const room=y-84*u,W=Math.min(Math.max(500*u,w*.3),room*.4/.1766,w-80*u),n=$('#name');n.style.width=W+'px';n.style.top=84*u+room*.66+'px';const sx=w/2-118*u,sy=84*u+room*.29,dy=h*.7-sy,q=Math.hypot(sx,dy);SUN.at=[w/2+sx,sy];SUN.dir=[sx/q,dy/q]}

/* ---------- moving about ---------- */
function go(p){closeMenu();if(p===page)return;page=p;document.body.dataset.page=p;document.querySelectorAll('.page').forEach(e=>e.classList.toggle('on',e.id===p));document.querySelectorAll('nav button').forEach(b=>b.dataset.p===p?b.setAttribute('aria-current','page'):b.removeAttribute('aria-current'));(p==='settings'?$('#side'):document.body).append($('#save'));if(p==='settings')info();if(p==='card'){cards();sets()}if(p==='home')dock();if(p==='perf')perf();bar();kick()}
{const NI={home:'play',settings:'gear',card:'screen',saves:'folder',perf:'pulse',help:'help'};document.querySelectorAll('nav button').forEach(b=>{b.insertAdjacentHTML('afterbegin',icon(NI[b.dataset.p]));b.onclick=()=>go(b.dataset.p)})}
$('#q').oninput=e=>{query=e.target.value.trim();if(query&&page!=='settings')go('settings');rail();list();const f=query&&document.querySelector('.row');if(f)pickRow(f.dataset.k)};
addEventListener('keydown',e=>{if(e.key==='F5'||e.ctrlKey&&/^[rpsfgu]$/i.test(e.key))return e.preventDefault();if($('#ask').open)return;const typing=e.target.matches('input[type=text]');if(e.key==='Escape'){if(menuEl)return closeMenu();if(query||typing){$('#q').blur();setTab(tab)}else go('home')}else if(typing||e.ctrlKey||e.altKey||e.metaKey)return;else if(e.key==='/'){e.preventDefault();$('#q').focus()}
 else if(page==='settings'&&/^[qe]$/i.test(e.key)){const i=TABS.findIndex(t=>t[0]===tab)+(e.key.toLowerCase()==='e'?1:-1);setTab(TABS[(i+TABS.length)%TABS.length][0])}
 else if(page==='settings'&&(e.key==='ArrowDown'||e.key==='ArrowUp')&&e.target.type!=='range'&&!menuEl){e.preventDefault();const R=[...document.querySelectorAll('.row')],i=R.findIndex(r=>r.dataset.k===at),n=R[Math.max(0,Math.min(R.length-1,i+(e.key==='ArrowDown'?1:-1)))];n?.querySelector('[aria-checked=true],button,input')?.focus();n?.scrollIntoView({block:'nearest'})}});
let rz;addEventListener('resize',()=>{closeMenu();place();clearTimeout(rz);rz=setTimeout(sky,140);last=0;kick()});
tabsDraw();list();saves();dock();help();side();const from=location.hash.slice(1);go(CAM[from]?from:'home');place();if(still)cam=CAM[page];sky();if(MG)stars=MG.prog(STAR_F,STAR_V);last=performance.now();kick();setTimeout(prep,60);
if(window.HOST){tell('look');tell('shaders');tell('unused');tell('card')}
tell('ready');
