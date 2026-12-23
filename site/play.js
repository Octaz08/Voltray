// The game: a wireless mouse runs across a desk. Bumps and time use up its battery.
{
const stage=$('stage'),cv=$('game'),c=cv.getContext('2d'),K='#15130A',Y='#FFD91A';
let px=1;const snap=v=>Math.round(v*px)/px; // whole screen pixels keep edges sharp
let W=0,H=0,G=0,mode='demo',size='min',last=0,raf=0,shown='';
let seen=true,best=0;let t,x0,y,vy,batt,dist,things,nextThing,nextCharge,hurt,alerts,squash;
const reset=()=>{t=0;y=0;vy=0;batt=34;dist=0;things=[];nextThing=mode==='demo'?.4:1.6;nextCharge=0;hurt=0;alerts={};squash=0;shown='';$('over').innerHTML=''};
const fit=()=>{const r=stage.getBoundingClientRect(),d=devicePixelRatio||1;if(!r.width)return;W=r.width;H=r.height;px=d;cv.width=Math.round(W*d);cv.height=Math.round(H*d);cv.style.width=cv.width/d+'px';cv.style.height=cv.height/d+'px';c.setTransform(cv.width/W,0,0,cv.height/H,0,0);G=snap(H-104);x0=W<700?W*.2:W*.24;draw()};
const speed=()=>Math.min(300+t*3,430)*(W<700?.86:1);
const jump=()=>{if(y===0){vy=790;squash=-.18}};
const rnd=(a,b)=>a+Math.random()*(b-a);

function step(dt){
  t+=dt;const s=speed();dist+=s*dt;
  if(vy||y){vy-=2250*dt;y+=vy*dt;if(y<=0){y=0;vy=0;squash=.2}}
  squash*=Math.exp(-9*dt);hurt=Math.max(0,hurt-dt);
  if((nextThing-=dt)<0){things.push({k:['mug','can','cactus','books'][Math.floor(rnd(0,4))],x:W+60});nextThing=rnd(1.25,2.1)}
  const on=$('von').checked;
  if(mode==='play'){
    batt-=1.7*dt;
    // you only know it's time to plug in when something tells you
    if(on&&batt<=21&&(nextCharge-=dt)<0){things.push({k:'charge',x:W+60+(nextThing<.7?230:90)});nextThing=Math.max(nextThing,1.5);nextCharge=5}
  }
  for(const o of things){
    o.x-=s*dt;
    const dx=o.x-x0;
    if(mode==='demo'&&o.k!=='charge'&&dx>0&&dx<s*.27)jump();
    if(o.gone||Math.abs(dx)>40)continue;
    if(o.k==='charge'){if(y>28){o.gone=1;batt=Math.min(100,batt+26);alerts={}}}
    else if(y<34&&Math.abs(dx)<34&&!hurt&&mode==='play'){hurt=1;batt-=6;o.hit=1}
  }
  things=things.filter(o=>o.x>-90&&!(o.k==='charge'&&o.gone));
  if(mode==='play'){if(batt<=0)finish();overlay()}
}

function overlay(){
  if(!$('von').checked){if(shown!=='off'){shown='off';$('over').innerHTML=''}return}
  const m=Math.max(0,Math.round(batt)),warn=batt<=20,stageKey=t<4.5?'start':batt<=10?'crit':warn?'low':'';
  const secs=n=>`About ${Math.max(1,Math.round(n/1.7))} s left`;
  const key=[size,m,stageKey].join();if(key===shown)return;
  const o=$('over');
  if(shown===''||shown==='off'||shown.split(',')[0]!==size||!o.firstChild)o.innerHTML='<div id="lv"></div><div id="al"></div>';
  $('lv').innerHTML=size==='min'
    ?`<div class="glass ov-min"><div>${icon('headset',80)}80%</div><div style="color:${colourOf(m)}">${icon('mouse',m)}${m}%</div></div>`
    :`<div class="glass lines">${line('headset','Headset','About 14 h left',80)}${line('mouse','Mouse',secs(m),m)}</div>`;
  if(alerts.key!==stageKey||!$('al').firstChild){alerts.key=stageKey;
    $('al').innerHTML=stageKey==='start'?`<div class="glass lines alert" style="--d:4.5s"><b>Charge before you play</b>${line('mouse','Mouse',secs(m),m)}</div>`
    :stageKey?`<div class="glass lines alert" style="--c:${colourOf(m)};--d:9s">${line('mouse','Mouse is low','Grab the next charger',m)}</div>`:'';
  }else if(stageKey){const last=$('al').querySelector('.li');if(last)last.outerHTML=stageKey==='start'?line('mouse','Mouse',secs(m),m):line('mouse','Mouse is low','Grab the next charger',m)}
  shown=key;
}

function finish(){
  batt=0;mode='done';stage.classList.remove('on');stage.classList.add('done');$('over').innerHTML='';
  const on=$('von').checked,s=Math.round(t),record=best&&s>best;best=Math.max(best,s);
  $('endT').textContent=record?`${s} seconds, your best so far.`:`Your mouse died after ${s} seconds.`;
  $('endP').textContent=on?'You saw it coming at least. Jump for the chargers, and keep off the mugs: every bump costs 6%.':'And nothing told you. Turn Voltray on, and it warns you while there\'s still time to plug in.';
  $('swap').textContent=on?'Try it without Voltray':'Play with Voltray';$('end').hidden=false;
}
function begin(){mode='play';document.activeElement?.blur();reset();$('end').hidden=true;stage.classList.remove('done');stage.classList.add('on');stage.scrollIntoView();wake()}

/* drawing */
const block=(x,y,w,h,r,f)=>{c.fillStyle=f;c.beginPath();c.roundRect(x,y,w,h,r);c.fill()};
function skyline(k,colour,base,seed,w){ // far away keycaps
  const off=dist*k,n0=Math.floor(off/w);
  for(let i=n0-1;i<n0+W/w+2;i++){const r=Math.abs(Math.sin(i*12.9898+seed)*43758.5453)%1,h=snap(base*(.45+r*.75)),x=snap(i*w-off);
    c.fillStyle=colour;c.beginPath();c.moveTo(x+4,G);c.lineTo(x+w*.13,G-h+10);c.quadraticCurveTo(x+w*.15,G-h,x+w*.25,G-h);c.lineTo(x+w*.75,G-h);c.quadraticCurveTo(x+w*.85,G-h,x+w*.87,G-h+10);c.lineTo(x+w-4,G);c.fill();
    c.fillStyle='#ffffff30';c.beginPath();c.roundRect(x+w*.23,G-h+7,w*.54,Math.min(h*.5,w*.42),8);c.fill()}
}
const boltPath=(x,y,h)=>new Path2D(bolt(x,y,h));
function thing(o){const x=snap(o.x);c.save();c.translate(x,G);if(o.hit)c.rotate(.5);
  if(o.k==='mug'){c.strokeStyle='#fff';c.lineWidth=7;c.beginPath();c.arc(20,-22,11,-1.5,1.6);c.stroke();block(-20,-44,40,44,[4,4,9,9],'#fff');c.fillStyle='#E4572E';c.fillRect(-20,-28,40,10)}
  if(o.k==='can'){block(-15,-52,30,52,6,'#E4572E');block(-12,-55,24,5,2,'#fff');c.fillStyle='#fff';c.fill(boltPath(-7,-38,24))}
  if(o.k==='cactus'){block(-7,-56,14,40,7,'#1F7A4D');block(-19,-46,8,18,4,'#1F7A4D');block(-19,-34,16,8,4,'#1F7A4D');block(11,-40,8,14,4,'#1F7A4D');block(3,-34,16,8,4,'#1F7A4D');block(-16,-20,32,20,[3,3,7,7],'#fff')}
  if(o.k==='books'){block(-25,-15,50,15,3,'#2B5FD9');block(-21,-29,44,14,3,'#fff');block(-24,-42,42,13,3,'#E4572E')}
  if(o.k==='charge'){const b=Math.sin(t*6)*4;c.translate(0,-88+b);c.fillStyle='#fff';c.beginPath();c.arc(0,0,27,0,7);c.fill();c.lineWidth=5;c.strokeStyle='#21a34a';c.stroke();c.fillStyle='#21a34a';c.fill(boltPath(-9,-15,30))}
  c.restore()}
function hero(){
  const dead=mode==='done',roll=dist*.09;c.save();
  c.fillStyle='#0003';c.beginPath();c.ellipse(x0,G+5,Math.max(16,36-y*.12),5,0,0,7);c.fill();
  c.translate(snap(x0),G-snap(y));c.rotate(dead?0:-vy*.00022+(hurt?Math.sin(hurt*40)*.12:0));c.scale(1.18*(1+squash),1.18*(1-squash));
  if(!dead&&!y){c.strokeStyle='#fff';c.lineWidth=4;c.lineCap='round';for(let i=0;i<3;i++){const l=10+((roll+i*17)%22);c.beginPath();c.moveTo(-46-l,-8-i*10);c.lineTo(-44,-8-i*10);c.stroke()}}
  c.fillStyle=K;c.beginPath();c.moveTo(-34,0);c.bezierCurveTo(-40,-26,-22,-42,0,-40);c.bezierCurveTo(20,-38,36,-22,38,-5);c.quadraticCurveTo(38,0,32,0);c.closePath();c.fill();
  c.strokeStyle='#fff5';c.lineWidth=2.5;c.beginPath();c.moveTo(4,-39);c.bezierCurveTo(6,-26,4,-18,-2,-13);c.stroke();
  c.save();c.translate(20,-31);c.rotate(roll*.3);block(-6,-6,12,12,5,'#fff');c.restore();
  if(dead){c.strokeStyle='#fff';c.lineWidth=3;c.beginPath();c.moveTo(16,-19);c.lineTo(24,-11);c.moveTo(24,-19);c.lineTo(16,-11);c.stroke()}
  else{c.fillStyle='#fff';c.beginPath();c.arc(20,-15,5.5,0,7);c.fill();c.fillStyle=K;c.beginPath();c.arc(22,-15,2.6,0,7);c.fill()}
  c.restore()}
function draw(){
  if(!W)return;c.clearRect(0,0,W,H);
  const sr=Math.min(W*.36,H*.3);c.fillStyle='#FFE766';c.beginPath();c.arc(W*.76,G-sr*.55,sr,0,7);c.fill();
  skyline(.1,'#F4C400',Math.min(H*.3,230),1,W<700?92:150);skyline(.24,'#DFA800',Math.min(H*.17,130),7,W<700?70:112);
  c.fillStyle=K;c.fillRect(0,G,W,H-G);
  c.fillStyle='#ffffff26';for(let x=-snap(dist%120);x<W;x+=120)c.fillRect(x,G+9,54,3);
  things.forEach(thing);hero();
}
function loop(now){raf=0;const dt=Math.min(.033,(now-last)/1000||0);last=now;
  if(mode==='done'){draw();return}
  if(!seen||document.hidden)return;
  recheck();step(dt);draw();raf=requestAnimationFrame(loop)}
const wake=()=>{if(!raf&&seen&&!(calm&&mode==='demo')){last=performance.now();raf=requestAnimationFrame(loop)}};

$('start').onclick=begin;$('again').onclick=begin;
$('swap').onclick=()=>{$('von').checked=!$('von').checked;begin()};
$('von').onchange=()=>{shown='';$('ovl').style.visibility=$('von').checked?'':'hidden'};
segment($('ovl'),v=>{size=v;if(mode==='demo')preview()});
stage.addEventListener('pointerdown',e=>{if(mode==='play'&&!e.target.closest('.ctrl,.nav,.end'))jump()});
addEventListener('keydown',e=>{if(mode==='play'&&seen&&(e.code==='Space'||e.code==='ArrowUp')){e.preventDefault();if(!e.repeat)jump()}});
const preview=()=>{const L=[['headset','Headset','About 14 h left',80],['mouse','Mouse','About 40 min left',18],['controller','Controller','Charging',61,1]];
  $('over').innerHTML=size==='min'?`<div class="glass ov-min">${L.map(([k,,,l,g])=>`<div style="color:${colourOf(l,g)}">${icon(k,l,g)}${l}%</div>`).join('')}</div>`:`<div class="glass lines">${L.map(a=>line(...a)).join('')}</div>`};
const resized=new ResizeObserver(fit);resized.observe(stage);onPixels.push(()=>{fit();shown='';if(mode==='demo')preview()});
reset();preview();fit();
const inView=new IntersectionObserver(e=>{seen=e.at(-1).isIntersecting;wake()});inView.observe(stage);
document.addEventListener('visibilitychange',wake);
$('quit').onclick=()=>{mode='demo';reset();stage.classList.remove('done');$('end').hidden=true;preview();draw();wake()};
window.voltrayGame={state:()=>({mode,batt,t,x0,s:speed(),things:things.map(o=>({k:o.k,x:o.x}))}),jump}; // handy for checking the page
}
