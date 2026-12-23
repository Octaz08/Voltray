// Voltray device icons: three sets, drawn on the pixel grid of the size asked for.
const KINDS=['headset','mouse','controller','keyboard','earbuds','speaker','other'];
const R=Math.round,P=(a)=>a.map(v=>typeof v==='number'?+v.toFixed(3):v).join(' ');
const rr=(x,y,w,h,r)=>{r=Math.min(r,w/2,h/2);return P(['M',x+r,y,'H',x+w-r,'A',r,r,0,0,1,x+w,y+r,'V',y+h-r,'A',r,r,0,0,1,x+w-r,y+h,'H',x+r,'A',r,r,0,0,1,x,y+h-r,'V',y+r,'A',r,r,0,0,1,x+r,y,'Z'])};
const rb=(x,y,w,h,a,b)=>P(['M',x+a,y,'H',x+w-a,'A',a,a,0,0,1,x+w,y+a,'V',y+h-b,'A',b,b,0,0,1,x+w-b,y+h,'H',x+b,'A',b,b,0,0,1,x,y+h-b,'V',y+a,'A',a,a,0,0,1,x+a,y,'Z']);
const ci=(cx,cy,r)=>P(['M',cx-r,cy,'A',r,r,0,1,1,cx+r,cy,'A',r,r,0,1,1,cx-r,cy,'Z']);
// nearest whole number with the parity wanted (so a shape can sit exactly in the middle)
const near=(v,par)=>{if(par==null)return R(v);const a=R(v);if(a%2===par%2)return a;return v>a?a+1:a-1};
const even=(v,par)=>{v=R(v);return v%2===par%2?v:v-1};
// charging bolt, 12 wide for 20 high
const boltW=h=>h*.6;
const bolt=(x,y,h)=>{const k=h/20;return 'M'+[[9.5,0],[5.5,0],[0,11.8],[5,11.8],[2.5,20],[4,20],[12,7.8],[7.2,7.8]].map(([a,b])=>P([x+a*k,y+b*k])).join('L')+'Z'};
// gamepad silhouette with two grips
const pad=(x,y,w,h,i=0)=>{const X=v=>x+v*w/100,Y=v=>y+v*h/70;return P(['M',X(27),Y(0),'H',X(73),'C',X(87),Y(0),X(93),Y(9),X(96),Y(26),'L',X(100),Y(52),'C',X(101.500),Y(63),X(96),Y(70),X(89),Y(70),'C',X(83),Y(70),X(79),Y(66),X(75),Y(59),'C',X(72),Y(53.500),X(69),Y(52),X(64),Y(52),'H',X(36),'C',X(31),Y(52),X(28),Y(53.500),X(25),Y(59),'C',X(21),Y(66),X(17),Y(70),X(11),Y(70),'C',X(4),Y(70),X(-1.500),Y(63),X(0),Y(52),'L',X(4),Y(26),'C',X(7),Y(9),X(13),Y(0),X(27),Y(0),'Z'])};
const plus=(cx,cy,l,t)=>P(['M',cx-t/2,cy-l/2,'H',cx+t/2,'V',cy-t/2,'H',cx+l/2,'V',cy+t/2,'H',cx+t/2,'V',cy+l/2,'H',cx-t/2,'V',cy+t/2,'H',cx-l/2,'V',cy-t/2,'H',cx-t/2,'Z']);
const padKeys=(w,h)=>{if(w<14)return[plus(3.5,3.5,3,1),rr(w-3,2,1,1,0),rr(w-5,4,1,1,0)];if(w<24){const y=Math.max(3,R(h*.42)),a=R(w*.3),q=(x,yy)=>rr(x,yy,1,1,0);const m=w<18?1:1;return[plus(a+.5,y+.5,3,1),q(w-a-1+m,y-1),q(w-a-1-m,y+1)]}
 const cy=h*.41;return[plus(w*.3,cy,w*.19,w*.058),ci(w*.755,cy-w*.05,w*.042),ci(w*.655,cy+w*.05,w*.042)]};
const boardKeys=(w,h)=>{const cut=[];if(w<20){const y1=Math.max(1,Math.floor(h*.28)),y2=h-1-y1,q=(x,y,l=1)=>cut.push(rr(x,y,l,1,0));const m=w>12?2:1;for(let x=m;x<w/2-.6;x+=2){q(x,y1);if(w-1-x!==x)q(w-1-x,y1)}if(w%2===0&&(w/2-1-m)%2===0){}q(m,y2);q(w-1-m,y2);q(m+2,y2,w-2*m-4);return cut}
 const k=w<30?2:w*.072,n=5,m=w<30?R(w*.16):w*.145,st=(w-2*m-k)/(n-1),y1=w<30?R(h*.24):h*.24,y2=h-y1-k,r=w<30?.4:k*.3;const S=v=>w<30?R(v):v;for(const i of[0,1]){cut.push(rr(S(m+i*st),y1,k,k,r),rr(w-k-S(m+i*st),y1,k,k,r))}cut.push(rr((w-k)/2,y1,k,k,r));cut.push(rr(m,y2,k,k,r),rr(w-m-k,y2,k,k,r),rr(w<30?R(m+st):m+st,y2,w-2*(w<30?R(m+st):m+st),k,r));return cut};
/* Solid silhouettes. box = largest side in px, par = parity wanted for centring.
   returns {w,h,on:[paths],cut:[paths]} in px */
function solid(kind,b,par,detail=true,pv=null){
 const ev=v=>even(v,par),eh=v=>near(v,pv);
 if(kind==='headset'){const w=ev(b),h=eh(b*.96),t=Math.max(1.5,b*.135),cw=Math.max(2,R(w*.29)),ch=R(h*.47),r=w/2;
  const band=P(['M',0,h-ch/2,'V',r,'A',r,r,0,0,1,w,r,'V',h-ch/2,'H',w-t,'V',r,'A',r-t,r-t,0,0,0,t,r,'V',h-ch/2,'Z']);
  return{w,h,on:[band,rr(0,h-ch,cw,ch,cw*.42),rr(w-cw,h-ch,cw,ch,cw*.42)],cut:[]}}
 if(kind==='mouse'){const h=eh(b),w=ev(b*.66),s=w%2?Math.max(1,2*Math.floor(b*.06)+1):Math.max(2,2*R(b*.055)),y=Math.max(1,R(h*.17)),l=Math.max(2,R(h*.24));
  return{w,h,on:[rr(0,0,w,h,w/2)],cut:detail?[rr((w-s)/2,y,s,l,s/2)]:[]}}
 if(kind==='controller'){const w=ev(b*1.08),h=eh(w*(w<12?.76:.69)),d=Math.max(1.6,w*.13),cy=h*.37;
  return{w,h,on:[pad(0,0,w,h)],cut:detail&&w>=10?padKeys(w,h):[]}}
 if(kind==='keyboard'){const w=ev(b*1.08),h=eh(w*.62),cut=detail?boardKeys(w,h):[];
  return{w,h,on:[rr(0,0,w,h,Math.max(1.5,w*.14))],cut}}
 if(kind==='earbuds'){const w=ev(b*1.04),h=eh(b*.98),g0=Math.max(2,R(w*.17)),gap=(w-g0)%2?g0+1:g0,d=(w-gap)/2,st=d<4?1.5:d<9?2:d*.36;
  return{w,h,on:[ci(d/2,d/2,d/2),rb(d-st,d/2,st,h-d/2,0,Math.min(st/2,d<9?.8:99)),ci(w-d/2,d/2,d/2),rb(w-d,d/2,st,h-d/2,0,Math.min(st/2,d<9?.8:99))],cut:[]}}
 if(kind==='speaker'){const h=eh(b),w=ev(b*.72),d1=w%2?Math.max(3,R(w*.52)|1):2*Math.max(2,R(w*.27)),d2=w%2?Math.max(1,R(w*.2)|1):Math.max(2,2*R(w*.1));
  const pb=Math.max(1,R(w*.2)),pt=Math.max(1,R(h*.12));
  return{w,h,on:[rr(0,0,w,h,Math.max(1.5,w*.2))],cut:detail?[ci(w/2,h-pb-d1/2,d1/2),ci(w/2,pt+d2/2,d2/2)]:[]}}
 const w=ev(b*1.08),h=eh(w*.56),t=w<18?1:R(w*.1),nb=Math.max(1,R(w*.09)),bw=w-nb-(w>20?1:0);
 return{w,h,on:[rr(0,0,bw,h,Math.max(1.5,h*.28)),rr(bw-(w>20?-1:1),h*.28,nb+(w>20?0:1),h*.44,nb*.6)],cut:detail?[rr(t,t,bw-2*t,h-2*t,Math.max(.5,h*.28-t))]:[]};
}
const TONE={dark:{n:'#ffffff',low:'#ffb900',crit:'#ff6363',chg:'#6ce48a',off:'#969696',badge:'#6ccb5f',bi:'#0c1a0c',track:['#fff',.28]},
 light:{n:'#1a1a1a',low:'#b06800',crit:'#c42b1c',chg:'#107c10',off:'#7d7d7d',badge:'#107c10',bi:'#fff',track:['#000',.2]}};
const tone=(th,s)=>{const c=TONE[th];return s.off?c.off:s.chg?c.chg:s.lvl<=10?c.crit:s.lvl<=20?c.low:c.n};
let uid=0;
const wrap=(n,body,defs='',scale=1)=>`<svg xmlns="http://www.w3.org/2000/svg" width="${n*scale}" height="${n*scale}" viewBox="0 0 ${n} ${n}">${defs?`<defs>${defs}</defs>`:''}${body}</svg>`;
// draw a solid glyph with its cuts really cut out
const solidMarkup=(g,x,y,fill,extra='')=>{const id='m'+uid++;return[`<mask id="${id}" maskUnits="userSpaceOnUse" x="${-9}" y="${-9}" width="999" height="999"><g transform="translate(${x} ${y})"><g fill="#fff">${g.on.map(d=>`<path d="${d}"/>`).join('')}</g><g fill="#000">${g.cut.map(d=>`<path d="${d}"/>`).join('')}</g></g>${extra}</mask>`,`<rect x="-9" y="-9" width="999" height="999" fill="${fill}" mask="url(#${id})"/>`]};
const arc=(c,r,lvl)=>{if(lvl>=100)return ci(c,c,r);const a=lvl/100*2*Math.PI;return P(['M',c,c-r,'A',r,r,0,lvl>50?1:0,1,c+r*Math.sin(a),c-r*Math.cos(a)])};
// box given to solid() inside the ring, per icon size: the largest that keeps an even gap to the ring
const IN={16:[9.3,10.9,10.5,10.5,9.1,10.3,10.5],20:[11.3,12.9,12.3,12.3,11.1,12.9,12.3],24:[13.5,16.8,14.2,16.2,14.8,15.8,16.2],28:[17.5,20.3,17.9,19.9,16.7,18.7,19.9],32:[19.3,22.9,19.7,21.7,18.7,20.9,21.7],40:[23.5,28.9,25.5,25.5,23.5,26.9,27.3],48:[28,35,31,31,28.2,31,32.8]},INF=[.7,.875,.775,.775,.705,.775,.82];
/* set 1: solid device in a fine ring */
function set1(kind,n,th,s,scale){const col=tone(th,s),[tc,ta]=TONE[th].track,c=n/2;
 const sw=n<20?1.5:n<30?2:R(n/12*2)/2,r=c-sw/2,inner=c-sw;
 const ki=KINDS.indexOf(kind),g=solid(kind,IN[n]?IN[n][ki]:Math.max(6,inner*2*INF[ki]),n%2,true,n%2),x=(n-g.w)/2,y=(n-g.h)/2;
 let defs='',body=`<circle cx="${c}" cy="${c}" r="${r}" fill="none" stroke="${tc}" stroke-opacity="${ta}" stroke-width="${sw}"/><path d="${arc(c,r,s.lvl)}" fill="none" stroke="${col}" stroke-width="${sw}"/>`;
 const[d,b]=solidMarkup(g,x,y,s.chg?TONE[th].n:col);defs+=d;body+=b;
 if(s.chg){const h=n<20?9:n<24?10:n<28?12:n<32?13:R(n*.44),bx=n-boltW(h),by=n-h,id='k'+uid++;defs+=`<mask id="${id}" maskUnits="userSpaceOnUse" x="0" y="0" width="${n}" height="${n}"><rect width="${n}" height="${n}" fill="#fff"/><path d="${bolt(bx,by,h)}" fill="#000" stroke="#000" stroke-width="${n<24?2.2:n*.1}" stroke-linejoin="round"/></mask>`;
  body=`<g mask="url(#${id})">${body}</g><path d="${bolt(bx,by,h)}" fill="${col}"/>`}
 return wrap(n,body,defs,scale)}
/* bar format: the same solid device as the ring, above a level bar */
function setBar(kind,n,th,s,scale){const col=tone(th,s),[tc,ta]=TONE[th].track,bh=Math.max(2,R(n/9)),gap=Math.max(1,R(n/12)),room=n-bh-gap;
 const f={headset:1.04,mouse:1,controller:1.06,keyboard:1.06,earbuds:1.02,speaker:1,other:1.04}[kind];
 const g=solid(kind,room*f,n%2,true,room%2),x=(n-g.w)/2,y=(room-g.h)/2;let extra='',b2='';
 let m='',md='';
 if(s.chg){const h=n<20?8:n<24?9:n<28?10:n<32?12:R(n*.4),bx=n-boltW(h),by=n-h,id='k'+uid++;
  md=`<mask id="${id}" maskUnits="userSpaceOnUse" x="0" y="0" width="${n}" height="${n}"><rect width="${n}" height="${n}" fill="#fff"/><path d="${bolt(bx,by,h)}" fill="#000" stroke="#000" stroke-width="${n<24?2:n*.09}" stroke-linejoin="round"/></mask>`;m=` mask="url(#${id})"`;b2=`<path d="${bolt(bx,by,h)}" fill="${col}"/>`}
 const[d,b]=solidMarkup(g,x,y,s.chg?TONE[th].n:col),fw=Math.max(bh,R(n*s.lvl/100));
 return wrap(n,`<g${m}>`+b+`<path d="${rr(0,n-bh,n,bh,bh/2)}" fill="${tc}" fill-opacity="${ta}"/><path d="${rr(0,n-bh,fw,bh,bh/2)}" fill="${col}"/></g>`+b2,d+md,scale)}
/* earbuds with a level each: the ring, or the bar, in two halves. The ring fills from the bottom up. */
function setTwo(look,n,th,sides,scale){const[tc,ta]=TONE[th].track,cols=sides.map(lvl=>tone(th,{lvl})),c=n/2,isBar=look==='bar',bh=Math.max(2,R(n/9)),room=isBar?n-bh-Math.max(1,R(n/12)):n;
 const g=solid('earbuds',isBar?room*1.02:IN[n]?IN[n][4]:Math.max(6,(n-2*(n<20?1.5:n<30?2:R(n/12*2)/2))*INF[4]),n%2,true,room%2);
 let body=cols.map((col,i)=>`<g transform="translate(${(n-g.w)/2} ${(room-g.h)/2})" fill="${col}"><path d="${g.on[2*i]}"/><path d="${g.on[2*i+1]}"/></g>`).join('');
 if(isBar){const w=(n-2*Math.max(1,R(n/20)))/2;
  sides.forEach((lvl,i)=>{const x=i?n-w:0;body+=`<path d="${rr(x,n-bh,w,bh,bh/2)}" fill="${tc}" fill-opacity="${ta}"/><path d="${rr(x,n-bh,Math.max(bh,R(w*lvl/100)),bh,bh/2)}" fill="${cols[i]}"/>`})}
 else{const sw=n<20?1.5:n<30?2:R(n/12*2)/2,r=c-sw/2,start=Math.asin(Math.max(1,R(n/24))/r),span=Math.PI-2*start;
  sides.forEach((lvl,i)=>{const dir=i?1:-1,at=a=>[c+dir*r*Math.sin(a),c+r*Math.cos(a)],half=part=>P(['M',...at(start),'A',r,r,0,0,i?0:1,...at(start+span*part)]);
   body+=`<path d="${half(1)}" fill="none" stroke="${tc}" stroke-opacity="${ta}" stroke-width="${sw}"/><path d="${half(lvl/100)}" fill="none" stroke="${cols[i]}" stroke-width="${sw}"/>`})}
 return wrap(n,body,'',scale)}
