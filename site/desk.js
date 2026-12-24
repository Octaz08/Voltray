// Pick your own gear, and watch your taskbar build itself.
const onDesk=[]; // told when the gear on the desk changes
let gearOnDesk;
{
// models named here are all on Voltray's supported list
const D=[
 ['headset','Headset','#4CC2FF',80,.32,['SteelSeries Arctis Nova 5','Logitech PRO X 2','Razer BlackShark V2 HyperSpeed','HyperX Cloud III','Corsair Virtuoso','Audeze Maxwell','Sony INZONE H5']],
 ['mouse','Mouse','#B79BFF',18,.35,['Logitech on Lightspeed','Razer Viper','Razer DeathAdder','SteelSeries Aerox','Corsair M75','Pulsar','LAMZU']],
 ['keyboard','Keyboard','#4FD1B5',64,1.5,['Logitech G915','Razer BlackWidow','Corsair K70','ASUS ROG Azoth','Keychron over Bluetooth','NuPhy']],
 ['controller','Controller','#F5A55B',47,.45,['Xbox controller','PS5 DualSense','PS4 DualShock 4','8BitDo','GameSir']],
 ['earbuds','Earbuds','#FF9AD0',45,.06,['Arctis GameBuds','AirPods','Galaxy Buds','Bluetooth earbuds']],
 ['speaker','Speaker','#FFD91A',35,.12,['JBL speaker','Bose speaker','Bluetooth speaker']]
].map(([k,n,c,l,h,m],i)=>({k,n,c,l,h,m,sel:0,own:i<2,chg:false}));
// GameBuds and AirPods (the first two) give a level for each side; the lower one counts for everything else, as in the app
D[4].two=D[4].sides=[85,45];
gearOnDesk=()=>D.filter(d=>d.own);
let look='ring',theme='dark';
const boltSvg='<svg viewBox="0 0 12 20"><path fill="#15130A" d="'+bolt(0,0,20)+'"/></svg>';
const left=d=>{if(d.two)return`Left ${d.two[0]}%, right ${d.two[1]}%`;if(d.chg)return d.l>=100?'Charged':'Charging';const h=d.l*d.h;return h<1?`About ${Math.max(5,Math.round(h*12)*5)} min left`:h<48?`About ${Math.round(h)} h left`:`About ${Math.round(h/24)} days left`};
$('tiles').innerHTML=D.map((d,i)=>`<button class="tile" data-i="${i}" style="--c:${d.c}">${plain(d.k,'currentColor',innerWidth<900?52:80)}${d.n}</button>`).join('');
function bar(){
  const mine=D.filter(d=>d.own),th=theme;$('mybar').className='mybar '+th;let h;
  const num=(d,extra='')=>`<span class="numic" style="color:${colourOf(d.l,d.chg,th)}">${plain(d.k,'currentColor',20)}${d.l}${extra}</span>`;
  if(look==='one'&&mine.length){const low=mine.reduce((a,b)=>b.l<a.l?b:a);h=num(low,mine.length>1?`<small>+${mine.length-1}</small>`:'')}
  else h=mine.map(d=>look==='num'?num(d):`<span>${trayIcon(d,th,look)}</span>`).join('');
  $('mytray').innerHTML=h||'';
  onDesk.forEach(f=>f());
}
function rows(){
  D.forEach((d,i)=>$('tiles').children[i].setAttribute('aria-pressed',d.own));
  $('rows').innerHTML=D.map((d,i)=>d.own?`<div class="row" data-i="${i}" style="--c:${d.c}"><span class="chip">${plain(d.k,'#15130A',28)}</span><span><select id="model-${d.k}" aria-label="${d.n} model">${d.m.map((m,j)=>`<option value="${j}"${j===d.sel?' selected':''}>${m}</option>`).join('')}</select><small>${left(d)}</small></span><b>${d.l}%</b>${i<4?`<button aria-pressed="${d.chg}" aria-label="Plug in the ${d.n.toLowerCase()}">${boltSvg}</button>`:''}${d.two?['Left','Right'].map((s,j)=>`<i class="side">${s}</i><input type="range" id="level-${d.k}-${j}" data-side="${j}" min="1" max="100" value="${d.two[j]}" aria-label="${s} earbud level">`).join(''):`<input type="range" id="level-${d.k}" min="1" max="100" value="${d.l}" aria-label="${d.n} level">`}</div>`:'').join('')||'<p class="empty">Nothing yet. Tap a device above.</p>';
}
$('tiles').onclick=e=>{const b=e.target.closest('.tile');if(!b)return;const d=D[b.dataset.i];d.own=!d.own;rows();bar()};
const of=e=>D[e.target.closest('.row').dataset.i];
$('rows').addEventListener('input',e=>{const d=of(e);if(e.target.type==='range'){const v=+e.target.value;if(d.two){d.two[e.target.dataset.side]=v;d.l=Math.min(...d.two)}else d.l=v;const r=e.target.closest('.row');r.querySelector('b').textContent=d.l+'%';r.querySelector('small').textContent=left(d);bar()}else{d.sel=+e.target.value;if(d.sides){d.two=d.sel>1?null:d.sides;if(d.two)d.l=Math.min(...d.two);rows();bar();$('model-'+d.k).focus()}}});
$('rows').addEventListener('click',e=>{const b=e.target.closest('button');if(!b)return;const d=of(e);d.chg=!d.chg;b.setAttribute('aria-pressed',d.chg);b.closest('.row').querySelector('small').textContent=left(d);bar()});
segment($('look'),v=>{look=v;bar()});segment($('theme'),v=>{theme=v;bar()});
const now=new Date();$('myclock').textContent=String(now.getHours()).padStart(2,'0')+':'+String(now.getMinutes()).padStart(2,'0');
onPixels.push(()=>{rows();bar()});
rows();bar();
}
