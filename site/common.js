// Shared helpers: device icons from the app's own drawing code.
TONE.dark.low='#ffa01a';
const $=id=>document.getElementById(id);
const calm=matchMedia('(prefers-reduced-motion:reduce)').matches;
// Icons are drawn for the exact number of screen pixels they'll cover (as in the app), so edges stay sharp.
const dots=size=>Math.max(16,Math.round(size*(devicePixelRatio||1)));
// Zooming, or moving to another screen, changes the number of pixels: draw again, or everything goes soft.
const onPixels=[];
let pixels=devicePixelRatio;
const recheck=()=>{if(devicePixelRatio===pixels)return;pixels=devicePixelRatio;onPixels.forEach(f=>f());watch()};
const watch=()=>matchMedia(`(resolution:${pixels}dppx)`).addEventListener('change',recheck);
watch();addEventListener('resize',recheck);
const box=(size,svg)=>`<span class="ic" style="width:${size}px;height:${size}px">${svg}</span>`;
const icon=(kind,lvl,chg,theme='dark',look='ring',size=32)=>box(size,(look==='bar'?setBar:set1)(kind,dots(size),theme,{lvl:Math.max(1,Math.round(lvl)),chg},1));
// A device on the taskbar: earbuds that give a level each get a half for the left one and a half for the right one.
const trayIcon=(d,theme='dark',look='ring',size=32)=>d.two?box(size,setTwo(look,dots(size),theme,d.two,1)):icon(d.k,d.l,d.chg,theme,look,size);
const plain=(kind,colour,size=32)=>{const n=dots(size),g=solid(kind,n*.9,n%2,true,n%2),[d,b]=solidMarkup(g,(n-g.w)/2,(n-g.h)/2,colour);return box(size,wrap(n,b,d))};
const colourOf=(lvl,chg,theme='dark')=>tone(theme,{lvl:Math.round(lvl),chg});
const line=(kind,name,sub,lvl,chg)=>`<div class="li">${icon(kind,lvl,chg)}<span>${name}<small>${sub}</small></span><span style="color:${colourOf(lvl,chg)}">${Math.round(lvl)}%</span></div>`;
const segment=(box,fn)=>box.addEventListener('click',e=>{const b=e.target.closest('button');if(!b)return;for(const x of box.children)x.setAttribute('aria-pressed',x===b);fn(b.dataset.v)});
