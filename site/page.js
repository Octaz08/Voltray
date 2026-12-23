// Everything below the desk: alerts, battery health, G HUB, the gear list, the download.
{
const mine=()=>{const g=gearOnDesk();return g.length?g:[{k:'mouse',n:'Mouse',c:'#B79BFF',l:18,h:.35}]};
const timeLeft=(d,l=d.l)=>{const h=l*d.h;return h<1?`About ${Math.max(5,Math.round(h*12)*5)} min left`:h<48?`About ${Math.round(h)} h left`:`About ${Math.round(h/24)} days left`};
const lowest=()=>mine().reduce((a,b)=>b.l<a.l?b:a);

const soon=()=>{const low=mine().filter(d=>d.l<=30&&!d.chg).sort((a,b)=>a.l-b.l).slice(0,3);return low.length?low:[{...lowest(),l:Math.min(lowest().l,18)}]};

/* alerts */
const toast=(a,b)=>`<div class="glass toast"><b><svg><use href="#mark"/></svg>${a}</b>${b}</div>`;
const A=[
 {n:'Low battery',s:'At the level you choose, and again at 10%',on:1,f:()=>{const d=lowest(),l=Math.min(d.l,20);return toast(`${d.n} at ${l}%`,`${timeLeft(d,l)}. Plug it in when you can.`)}},
 {n:'Evening check',s:'At 22:00, what won\'t last tomorrow',f:()=>toast('Evening check',`Your ${lowest().n.toLowerCase()} won't last tomorrow. Plug it in tonight.`)},
 {n:'Charged',s:'When a device is full',f:()=>{const g=mine(),d=g.reduce((a,b)=>b.l>a.l?b:a);return toast(`${d.n} at 100%`,'Charged. You can unplug it.')}},
 {n:'Charge before you play',s:'When a game starts, what won\'t last',game:1,f:()=>`<div class="glass lines alert" style="--d:10s"><b>Charge before you play</b>${soon().map(d=>line(d.k,d.n,timeLeft(d),d.l)).join('')}</div>`},
 {n:'Levels in game',s:'All the time, in the corner you pick',game:1,f:()=>`<div class="glass ov-min">${mine().slice(0,4).map(d=>`<div style="color:${colourOf(d.l,d.chg)}">${icon(d.k,d.l,d.chg)}${d.l}%</div>`).join('')}</div>`}];
document.querySelectorAll('.switches').forEach(s=>{const game=s.dataset.where==='game';
  s.innerHTML=A.map((a,i)=>!!a.game===game?`<label class="sw"><input type="checkbox" id="alert-${i}"${a.on?' checked':''}><i></i><span>${a.n}<small>${a.s}</small></span></label>`:'').join('');
  s.addEventListener('change',e=>{A[+e.target.id.split('-')[1]].on=e.target.checked;cards()})});
// each alert keeps its own card, so switching one never touches the others
function cards(){
  A.forEach((a,i)=>{const id='card-'+i,old=$(id);if(!a.on){old?.remove();return}
    const html=a.f();if(old){if(old.dataset.h!==html){old.innerHTML=html;old.dataset.h=html}return}
    const el=document.createElement('div');el.id=id;el.style.order=i;el.innerHTML=html;el.dataset.h=html;$(a.game?'onGame':'onDesktop').append(el)});
  $('quiet').hidden=A.some(a=>a.game&&a.on);
  $('shottray').innerHTML=mine().map(d=>icon(d.k,d.l,d.chg,'dark','ring',24)).join('');
}

/* battery health */
const M=['Jan','Feb','Mar','Apr','May','Jun','Jul','Aug','Sep','Oct','Nov','Dec'];
const wear=[1.1,1.1,1.09,1.08,1.07,1.05,1.05,1.04,1.03,1.02,1.01,1];
let kind='headset',month=11;
const hours=(d,i)=>{const h=100*d.h*wear[i];return h<20?Math.round(h*10)/10:Math.round(h)};
$('bars').innerHTML=M.map((m,i)=>`<button data-i="${i}"><i></i><span>${m[0]}<span class="rest">${m.slice(1)}</span></span></button>`).join('');
function health(){
  const g=mine(),d=g.find(x=>x.k===kind)||g[0];kind=d.k;
  $('health').style.setProperty('--c',d.c);
  $('picks').innerHTML=g.map(x=>`<button data-k="${x.k}" aria-pressed="${x===d}" aria-label="${x.n}">${plain(x.k,'currentColor')}</button>`).join('');
  $('hval').textContent=`${hours(d,month)} h on a full charge`;
  const less=Math.round((hours(d,0)-hours(d,month))*10)/10;
  $('hsub').textContent=`Your ${d.n.toLowerCase()} in ${new Date(2026,month,1).toLocaleString('en',{month:'long'})}`+(less>0?`, ${less} h less than in January`:'');
  [...$('bars').children].forEach((b,i)=>{b.setAttribute('aria-pressed',i===month);b.setAttribute('aria-label',`${M[i]}: ${hours(d,i)} h`);b.firstChild.style.height=(hours(d,i)/hours(d,0)*86)+'%'});
}
$('picks').onclick=e=>{const b=e.target.closest('button');if(b){kind=b.dataset.k;health()}};
$('bars').onclick=e=>{const b=e.target.closest('button');if(b){month=+b.dataset.i;health()}};

/* every brand's own app, next to Voltray */
const TOOLS=[
 ['G HUB','Logitech','mouse','G502 Lightspeed',62,'G HUB\'s own number'],
 ['SteelSeries GG','SteelSeries','headset','Arctis Nova 5',80,'GG\'s own number'],
 ['Razer Synapse','Razer','keyboard','BlackWidow V3',45],
 ['Corsair iCUE','Corsair','headset','Virtuoso RGB',71],
 ['HyperX NGENUITY','HyperX','mouse','Pulsefire Haste 2',18],
 ['Armoury Crate','ASUS','keyboard','ROG Azoth',93],
 ['Xbox Accessories','Xbox','controller','Xbox controller',57],
 ['Windows Settings','Bluetooth','earbuds','Galaxy Buds',35]].map(([app,brand,k,n,l,own])=>({app,brand,k,n,l,own,open:true}));
$('tools').innerHTML=TOOLS.map((t,i)=>`<button class="tool" data-i="${i}">${plain(t.k,'currentColor',28)}<span><b>${t.app}</b><small></small></span></button>`).join('');
function tools(){
  TOOLS.forEach((t,i)=>{const b=$('tools').children[i];b.setAttribute('aria-pressed',t.open);b.querySelector('small').textContent=t.open?`${t.brand} only`:'Closed'});
  $('all').innerHTML=TOOLS.map(t=>line(t.k,t.n,t.open&&t.own||(t.brand==='Bluetooth'?'Read over Bluetooth':'Read directly'),t.l)).join('');
  $('closeAll').textContent=TOOLS.some(t=>t.open)?'Close them all':'Open them again';
}
$('tools').onclick=e=>{const b=e.target.closest('button');if(b){const t=TOOLS[b.dataset.i];t.open=!t.open;tools()}};
$('closeAll').onclick=()=>{const to=!TOOLS.some(t=>t.open);TOOLS.forEach(t=>t.open=to);tools()};
tools();

/* gear list */
const names={'':'All',headset:'Headsets',mouse:'Mice',keyboard:'Keyboards',controller:'Controllers',earbuds:'Earbuds',speaker:'Speakers'};
let want='',all=false;
$('kinds').innerHTML=Object.entries(names).map(([k,n])=>`<button data-v="${k}" aria-pressed="${!k}">${n}</button>`).join('');
const esc=s=>s.replace(/[&<>"]/g,c=>`&#${c.charCodeAt(0)};`);
const words=()=>$('q').value.toLowerCase().split(/\s+/).filter(Boolean);
const mark=(s,w)=>w.length?s.split(new RegExp('('+w.map(x=>x.replace(/[^\p{L}\p{N}]/gu,'\\$&')).join('|')+')','i')).map((p,i)=>i%2?`<mark>${esc(p)}</mark>`:esc(p)).join(''):esc(s);
function gear(){
  const w=words(),hit=GEAR.filter(([b,k,m])=>(!want||k===want)&&w.every(x=>`${b} ${k} ${names[k]} ${m}`.toLowerCase().includes(x)));
  const few=!all&&!w.length&&!want,show=few?hit.slice(0,8):hit;
  $('list').innerHTML=show.map(([b,k,m])=>`<div class="g">${plain(k,'#15130A',32)}<div><b>${mark(b,w)}</b><p>${mark(m,w)}</p></div></div>`).join('');
  $('count').textContent=!hit.length?'Not on the list yet. In the app, "Add a device" listens for 30 seconds and can often learn it.':w.length||want?`${hit.length} ${hit.length===1?'match':'matches'}`:'';
  $('more').hidden=!few;
}
$('q').oninput=gear;segment($('kinds'),v=>{want=v;gear()});$('more').onclick=()=>{all=true;gear()};gear();

/* on a phone or a Mac there's nothing to install: point to the address instead */
if(!/Windows/.test(navigator.userAgent)){
  document.querySelectorAll('.dl').forEach(a=>{if(a.closest('#install'))a.parentElement.hidden=true;else{a.href='#install';a.textContent='Get it for Windows 11'}});
  $('send').hidden=false;
  $('copy').onclick=async()=>{try{await navigator.clipboard.writeText('https://voltray.app');$('copy').textContent='Copied'}catch{$('copy').textContent='voltray.app'}};
}
onDesk.push(cards,health);cards();health();
onPixels.push(()=>{tools();gear()});
}
