const {createCanvas,Path2D}=require('@napi-rs/canvas'),W=1920,H=1080,canvas=createCanvas(W,H),c=canvas.getContext('2d')
const {cos,sin,PI,exp,pow}=Math,T=2*PI,cl=x=>Math.min(1,Math.max(0,x)),lin=(x,a,b)=>cl((x-a)/(b-a)),ease=(x,a,b)=>{let t=lin(x,a,b);return t*t*(3-2*t)},out=(x,a,b)=>1-(1-lin(x,a,b))**3,lerp=(x,y,t)=>x+(y-x)*t,gauss=x=>exp(-x*x)
const ink='#070b1f',blue='#426dff',white='#f6f7ff'
function at(x,y,z,r,a,fn){if(a<=.0001||z<=0)return;c.save();c.translate(x,y);c.rotate(r);c.scale(z,z);c.globalAlpha*=cl(a);fn();c.restore()}
function rect(x,y,w,h,k){c.fillStyle=k;c.fillRect(x,y,w,h)}
function dot(x,y,r,k){if(r<=0)return;c.beginPath();c.arc(x,y,r,0,T);c.fillStyle=k;c.fill()}
function glow(x,y,r,k,a){if(a<.001)return;let g=c.createRadialGradient(x,y,0,x,y,r);g.addColorStop(0,k);g.addColorStop(1,k+'00');at(0,0,1,0,a,()=>rect(x-r,y-r,2*r,2*r,g))}
function line(x,y,u,v,k,w=2){c.strokeStyle=k;c.lineWidth=w;c.beginPath();c.moveTo(x,y);c.lineTo(u,v);c.stroke()}
function txt(s,x,y,size,color=white,weight=500,align='center',family='Inter'){c.font=weight+' '+size+'px '+family;c.textAlign=align;c.textBaseline='middle';c.fillStyle=color;c.fillText(s,x,y)}
function path(d,col,w=2.5){c.strokeStyle=col;c.lineWidth=w;c.stroke(new Path2D(d))}
const symbols=['/','/','<','>','*','/','>','<','/','/','*','>','/','*','<','/','>','<','/','*']
const snippets=['сцена_07','правки','сценарий.txt','переход','дубль 05','эскиз_12','камера','монтаж','экспорт','обложка','палитра','свет','маска','ритм','кадр 103','музыка','титры','голос','цвет','новая версия']
function tint(x,y,w,h,top,bottom){
 const fill=c.createLinearGradient(x,y,x,y+h);fill.addColorStop(0,top);fill.addColorStop(1,bottom);rect(x,y,w,h,fill)
}
function intro(b){
 let x=960-1270*lin(b,8.48,10),grow=ease(b,1.66,2.96),vanish=1-ease(b,5.62,6.14)
 at(960,540,1,0,vanish,()=>{
 for(let s of [-1,1]){
 let len=lerp(210,987,out(b,0,.92));line(-len,s*42,len,s*42,'#53607f',1.8)
 let slit=s*(18+248*grow);at(slit,0,1,0,1-ease(b,3,3.54),()=>{glow(0,0,66,'#699aff',.25);line(-12,29,12,-29,white,5)})
 let R=s<0?-232:-132+145*ease(b,3.31,3.63)+219*ease(b,3.87,4.24)
 for(let d of [-1,1])line(R,d*42,R,d*(42+555*ease(b,3,3.45)),'#556595',1.5)
 at(s*(314+39*(1-out(b,3,3.55))),0,1,0,ease(b,3,3.3),()=>{line(-s*10,-13,s*9,0,white,4);line(-s*10,13,s*9,0,white,4)})
 }})
 for(let i=0;i<20;i++){
 let a=i*2.399+.12*b,r=382+((i*137)%535),d=(i*17%19)/19,when=4.05+(i%6)*.31,change=5.81+(i%4)*.12,p=ease(b,change,change+.31),k=out(b,when,when+.39)
 let scale=(.68+.54*d)*(.8+.2*k),drift=1+.8*ease(b,7.23,8.51)
 let X=960+cos(a)*r*drift,Y=540+sin(a)*r*.58*drift
 if(Math.abs(Y-540)<95&&Math.abs(X-960)<500)continue
 at(X,Y+17*(1-k),scale,.08*cos(i),k*(1-ease(b,7.49+d*.5,8.37))*(.36+.6*d),()=>{
 c.shadowColor='#93b8ff';c.shadowBlur=6+20*(1-k);if(d<.35)c.filter='blur(2px)'
 if(p<1)at(0,0,1,0,1-p,()=>txt(symbols[i],0,0,55))
 if(p>0)at(0,0,1,0,p,()=>txt(snippets[i],0,0,30,'#d7e4ff',400))
 })
 }
 let zoom=1+.23*ease(b,5.56,6.21)+.41*ease(b,7,7.52)
 at(x,540,zoom,0,1-ease(b,9.78,10.08),()=>{
 let a=ease(b,7.13,7.51),z=ease(b,7.91,8.24)
 glow(0,0,400,'#ee245b',.19*(a-z))
 at(0,0,1,0,1,()=>{c.transform(1,0,-.28,1,0,0);rect(-264+528*z,-47,528*(a-z),94,'#ff2458');rect(-264+528*a,-47,19*gauss((b-7.33)/.1),94,'#fff6ee')})
 let term=b<5.96?'идей':b<7?'эскизов':'дублей'
 let words=['Так','много',term],sz=[49,49,56],times=[3,3.48,b<5.96?3.96:b<7?5.96:7]
 let widths=words.map((w,i)=>{c.font='600 '+sz[i]+'px Inter';return c.measureText(w).width}),left=-(widths.reduce((x,y)=>x+y)+24)/2
 words.forEach((s,i)=>{let t=b-times[i],v=out(t,0,.34),flash=gauss((t-.12)/.12)+gauss((b-8.14)/.09)
 at(left+widths[i]/2,17*(1-v),1,0,v,()=>{glow(0,0,116,i===2?'#a2bbff':'#2454ff',flash*.54);c.shadowBlur=flash*23;c.shadowColor='#cbe5ff';txt(s,0,0,sz[i],flash>.6?white:a-z>.94?'#280f20':i<2?'#7399ff':white,600)})
 left+=widths[i]+12})
 })
}
const icon=[
'M-31 -21H31V21H-31Z M-31 -21L0 3L31 -21',
'M-26 0H26 M0 -26C-21 -23 -21 23 0 26C21 23 21 -23 0 -26 M-23 -12H23 M-23 12H23',
'M-29 -22H29V22H-29Z M-27 17L-8 -3L7 12L17 2L29 14',
'M-31 -21H31V21H-31Z M-13 -8L-21 0L-13 8 M13 -8L21 0L13 8 M5 -13L-5 13',
'M-30 -21H30V24H-30Z M-30 -6H30 M-15 -27V-14 M15 -27V-14 M-16 7H-8 M2 7H10',
'M0 -16V0L14 8']
const labels=['Бриф проекта','Сайт','Эскиз','Сценарий','Таймлайн','Рендер']
const ends=[[534,217],[940,371],[542,756],[974,854],[1450,297],[1542,835]]
const curves=['C411 527 372 217 534 217','C516 507 704 371 940 371','C425 551 413 756 542 756','C656 575 743 854 974 854','C726 134 886 1087 1450 297','C687 377 975 946 1542 835']
const arcLengths=curves.map(d=>{
 let [a,b,c,d1,e,f]=d.slice(1).split(" ").map(Number),x=270,y=540,L=0;
 for(let j=1;j<=500;j++){let t=j/500,u=1-t,X=270*u**3+3*a*u*u*t+3*c*u*t*t+e*t**3,Y=540*u**3+3*b*u*u*t+3*d1*u*t*t+f*t**3;L+=Math.hypot(X-x,Y-y);x=X;y=Y}
 return L
})
function net(b){
 const cross=ease(b,20.84,22.26),zl=ease(b,13.25,14.02)*(1-ease(b,19.26,20.18)),down=ease(b,15.56,15.85),right=ease(b,17.34,17.85)
 let z=1+zl*(.92-.55*right),x=960-z*lerp(960,780+50*down+639*right+11*(b-14),zl),y=540-z*lerp(540,249+549*down-240*right,zl)
 let origin=1440-1270*lin(b,8.48,10)-390*ease(b,10.64,11.38)
 let junction=origin+1290*ease(b,8.78,10.83)+390*ease(b,10.64,11.38)-1190*ease(b,10.8,12.88)
 at(x,y,z,0,1-cross,()=>{
 let appear=ease(b,8.48,8.77);glow(origin,540,85,'#215bff',appear*.8);dot(origin,540,appear*11,blue)
 for(let i=0;i<2;i++){
 c.beginPath()
 for(let n=0;n<=440;n++){let t=n/440,u=(t-.58)/.24,amp=85*ease(b,9.12,10.17)*(1-.69*ease(b,11.52,13))
 c.lineTo(lerp(origin,junction,t),540+amp*gauss(u)*sin(t*T*(4.4+i*.1)-b*3.1+i*.7)*sin(PI*t))}
 c.strokeStyle=i?'#8092c488':'#e9ecff';c.lineWidth=i?1.5:2.6;c.stroke()}
 let dock=ease(b,10.79,11.13)
 glow(junction,540,108,'#184aff',.82*dock);dot(junction,540,11*dock,'#336aff')
 at(junction-270,0,1,0,1,()=>curves.forEach((d,i)=>{
 let g=lin(b,11.04,13),m=(.4*g+.6*ease(g,0,1))**(.92+i*.092),l=arcLengths[i]
 if(!g)return
 c.setLineDash(g===1?[]:[m*l,2600]);path('M270 540'+d,'#dbe1fa',2.9);c.setLineDash([])
 }))
 })
 ends.forEach(([X,Y],i)=>{
 let arrival=out(b,13,13.24),theta=T*i/6+1.4*ease(b,21,22.5)+3.6*Math.max(0,b-22)

 let px=lerp(x+z*(X+junction-270),960+303*cos(theta),cross),py=lerp(y+z*Y,540+303*sin(theta),cross)
 if(!arrival)return
 if(cross>0)for(let h=1;h<=6;h++){let th=theta-h*.061;dot(px+cross*303*(cos(th)-cos(theta)),py+cross*303*(sin(th)-sin(theta)),cross*(10-h)*(1-ease(b,22.34,22.7)),"#c3eeff50")}
 at(px,py,lerp(z,1,cross),0,arrival*(1-ease(b,22.65,23.05)),()=>{
 glow(0,0,26,'#d6eeff',.46);dot(0,0,6+6*cross,white)
 let side=(i===2||i===3)?1:-1
 let pad=Math.min(px-36*z,1920-px-(i===0?258:199)*z,py+(side*60-33)*z,1080-py-(side*60+33)*z)
 at(0,side*60,1,0,ease(pad,8,66)*(1-ease(b,20.58,21.22))*(i<4?1-right*zl:1),()=>{
 c.save();c.beginPath();c.rect(-34,-34,68*ease(b,13,13.42),68);c.clip();path(icon[i],white)
 if(i===1||i===5){c.beginPath();c.arc(0,0,26,0,T);c.stroke()}c.restore()
 let cur=47
 for(let word of labels[i].split(' ')){
 let enter=out(b,13.32+Math.floor(i/2)*.24+cur/850,13.86+Math.floor(i/2)*.24+cur/850);c.font='500 29px Inter'
 at(cur,(1-enter)*18,1,0,enter,()=>txt(word,0,0,29,white,500,'left'));cur+=c.measureText(word).width+11}
 })
 })
 })
 if(b>21.85)at(960,540,1+3.3*ease(b,22.6,23.4),0,1,()=>{
 let g=c.createLinearGradient(-230,200,270,-200);g.addColorStop(0,'#1c31fa');g.addColorStop(1,'#52dafe')
 for(let i=0;i<6;i++){let a=T*i/6+1.4*ease(b,21,22.5)+3.6*Math.max(0,b-22)
 c.strokeStyle=g;c.lineWidth=34*ease(b,21.85,22.6);c.beginPath();c.arc(0,0,303,a-1.06*ease(b,21.85,22.6),a);c.stroke()}
 })
}
const names='Бриф Сайт Идея Формат Тон Слоган Эскизы Сцены Камера Маски Кривые Свет Музыка Бас Пульс Удары Тема Микс Голос Текст Дубли Паузы Акцент Тембр Сборка Слои Стыки Цвет Титры Экспорт'.split(' ')
const joints=[[-42,1103,81,-1],[218,895,61,0],[454,659,48,1],[763,493,38,2],[1062,355,28,3],[1360,306,18,4],[525,409,23,2],[838,234,21,3],[386,775,41,1],[694,741,30,8],[970,625,23,9],[1250,599,18,10],[636,903,24,8],[924,897,18,12],[1175,946,11,13],[267,690,19,1],[1178,209,17,4],[1194,506,17,10],[971,759,16,9],[1517,231,11,5]]
const tips=[[15,121,598],[15,273,509],[6,332,295],[6,529,231],[6,625,337],[7,717,123],[7,964,145],[7,939,254],[16,1125,94],[16,1324,143],[19,1507,106],[19,1649,180],[5,1617,310],[5,1457,404],[17,1252,414],[17,1420,477],[11,1570,536],[11,1610,626],[11,1392,664],[18,1253,736],[18,1298,817],[9,739,606],[12,625,817],[13,895,803],[13,1036,855],[14,1505,912],[14,1337,982],[12,817,989],[8,460,701],[6,616,435]]
const skeleton=joints.concat(tips.map(([p,x,y])=>[x,y,1.3,p]))
let times=[0],limbs=[]
skeleton.forEach(([x,y,r,p],i)=>{
 if(i===0)return
 let [u,v,w]=skeleton[p],dx=x-u,dy=y-v,l=Math.hypot(dx,dy),start=times[p];times[i]=start+l
 let points=[]
 for(let j=0;j<=60;j++){
 let t=j/60,q=t*(1-t)*l*(.33*sin(5*t+i*.81)+.052*sin(16*t+i)+.022*cos(t*26+i))
 points.push([u+t*dx-q*dy/l,v+t*dy+q*dx/l,lerp(Math.min(w,i<20?r*1.52:12),r,t)])}
 limbs.push({points,start,l})
})
function leaf(x,y,ang,scale,index){
 at(x,y,scale,ang,1,()=>{
 let g=c.createLinearGradient(0,-14,38,8);g.addColorStop(0,'#2d4d2e');g.addColorStop(1,index%2?'#99ac39':'#768c24')
 c.fillStyle=g;c.fill(new Path2D('M0 0Q12 -26 46 -7Q22 12 0 0'))
 path('M0 0Q20 -5 43 -7','#ccd692',1)
 })
}
function tree(b){
 let appear=ease(b,22.64,23.17)
 at(0,0,1,0,appear,()=>{
 if(b<23.5){c.beginPath();c.arc(1424,542,1660*ease(b,22.64,23.49),0,T);c.clip()}
 rect(0,0,W,H,'#f3e8d9')
 glow(1424,542,940,'#99ddff',1-ease(b,22.8,23.69))
 glow(921,485,1110,'#fffdf9',.85)
 const breeze=ease(b,30,32.2)
 for(let i=0;i<5;i++)glow(960+1040*cos(i*1.3+b*.024),540+680*sin(i*1.3),620,'#cddc54',.36*breeze)
 const busy=[];if(b<26.54)for(let i=0;i<30;i++){
 let k=i*2.399+ease(b,22.73,24.34)+.17*lin(b,24,25.39)+1.2*ease(b,25.19,26.49),r=220+(i*197%826)+1020*ease(b,25.16,26.58),d=(1+sin(k+i*5))*.5
 let X=960+r*cos(k),Y=540+r*.55*sin(k),scale=.82+1.6*d;let clear=busy.reduce((a,[x,y])=>Math.min(a,ease(Math.hypot((X-x)/250,(Y-y)/67),.65,1.22)),1);busy.push([X,Y]);at(X,Y,scale,0,clear*(.36+.63*d)*ease(b,22.9+i*.013,23.81+i*.013)*(1-ease(b,25.23,26.37)),()=>{
 if(d<.58)c.filter='blur('+(1-d)*5+'px)'
 dot(-12,0,7,'#eb9024');txt(names[i],0,0,29,'#442e21',500,'left')})
 }
 glow(960,510,1370,'#ffffff',gauss((b-26.23)/.51))
 at(960+10*breeze*sin(b*2),540+4*breeze*cos(b*2),.962+.048*breeze,.009*breeze*sin(1.91*b),1,()=>{
 c.translate(-960,-540)
 // Endpoints and labels share a distance clock. The root is drawn by the AIS strokes.
 const length=(b-25.5)*390
 limbs.forEach(({points,start,l},i)=>{
 let n=Math.min(60,Math.floor((length-start)/l*60))
 if(n<1||i===0)return
 for(let j=0;j<n;j++){
 let [x,y,w]=points[j],[u,v]=points[j+1],maturity=cl((length-start-l*j/60)/105)
 line(x,y,u,v,'#49262a',Math.max(1,w*maturity));if(w>18)line(x,y-w*.24*maturity,u,v-w*.24*maturity,'#854b3d49',w*.12*maturity)
 }
 })
 // Letterforms replace the root itself. The terminal strokes join the wood.
 at(218,895,1,-.671,1,()=>{
 let growth=ease(b,25.39,26.24)
 c.beginPath();c.rect(-345,-65,355*growth,130);c.clip()
 const bark='#49262a'
 for(let i=0;i<8;i++)line(-358,i*9-32,-239,i*9-32,bark,i%3===0?5:3)
 path('M-226 33L-199 -33H-192L-166 33M-214 10H-177M-144 -33V33M-113 23C-89 46 -49 27 -67 6C-74 -3 -108 0 -107 -20C-105 -41 -76 -39 -64 -27',bark,12)
 for(let i=0;i<7;i++)line(-46,i*10-30,1,i*9-27,bark,5)
 })

 // Measure once per frame after font setup. Leave space above the three rising branches.
 c.font='600 30px Inter'
 const labelRects=tips.map(([,x,y],i)=>{
 const offset=[0,2,8,29].includes(i)?-20:i===18?4:i===28?-9:-2
 const inset=i===28?36:14
 return {x,y:y+offset,right:x+inset+c.measureText(names[i]).width,offset,inset}
 })
 // Carry falling leaves behind the lettering, in the same transformed space.
 for(let i=0;i<16;i++){
 let p=lin(b,30+i*.23,34+i*.25),x=i*987%1880+87*sin(p*6+i),y=-50+p*1220
 let alpha=labelRects.reduce((a,{x:tx,y:ty,right})=>{
 const distance=Math.hypot(Math.max(0,tx-9-x,x-right),Math.max(0,Math.abs(y-ty)-19))
 return Math.min(a,ease(distance,28,66))
 },1)
 at(x,y,1,0,alpha,()=>leaf(0,0,i+6*p,.62*sin(PI*p),i))
 }
 tips.forEach(([p,x,y],i)=>{
 let t=25.5+times[i+20]/390,v=out(b,t,t+.46),hot=gauss((length-times[i+20])/125)
 at(x,y,.86+.14*v,0,v,()=>{
 glow(0,0,52,'#ffc540',hot);dot(0,0,7+hot*4,'#ed9220');txt(names[i],labelRects[i].inset,labelRects[i].offset+(i===18?6:-6)*(1-v),30,'#331f1d',600,'left')
 })
 })
 limbs.forEach(({points},i)=>{
 if(i%4===0||[20,21,23,24,31,34,36,39,41,43,47].includes(i))return
 let bloom=ease(b,31.55+.06*(i%11),32.87+.06*(i%11)),[x,y]=points[17+(i*13)%31],a=-1.24+(i%2)*2.6+.16*sin(b*2+i)
 // A leaf should never cover a label or its anchor.
 if(labelRects.some(({x:tx,y:ty,right})=>x>tx-48&&x<right+48&&Math.abs(y-ty)<65))return
 if(i%7===1||i===6||i===18||i===25)at(x,y,bloom,a,1,()=>{for(let j=0;j<5;j++)dot(12*cos(T*j/5),12*sin(T*j/5),11,'#ffefe7');dot(0,0,6,'#efaa43')})
 else {leaf(x,y,a,bloom,i);if(i%3===0||i%5===0)leaf(x,y,a-1.16,bloom*.74,i+1)}
 })
 })
 })
}
const fs=require('fs')
let atlas
function photo(i,x,y,w,h,pan=.5){
 const a=atlas.width/2-5,d=atlas.height/2-5,k=Math.min(a/w,d/h)
 c.drawImage(atlas,i%2*atlas.width/2+2+(a-w*k)*pan,Math.floor(i/2)*atlas.height/2+2+(d-h*k)*.5,w*k,h*k,x,y,w,h)
}
function box(x,y,w,h,r,col){c.beginPath();c.roundRect(x,y,w,h,r);c.fillStyle=col;c.fill()}
function ring(x,y,r,width,col,t=1){if(t<=0)return;c.beginPath();c.arc(x,y,r,-PI/2,-PI/2+T*t);c.lineWidth=width;c.strokeStyle=col;c.stroke()}
function portal(b){
 let m=ease(b,22.86,23.78)
 at(0,0,1,0,m,()=>{rect(0,0,W,H,'#f1ece5');glow(960,540,869,'#ffffff',1)
 for(let i=-16;i<=16;i++){line(960+i*82,0,960+i*82,H,'#d7d1cd',1);line(0,540+i*82,W,540+i*82,'#d7d1cd',1)}

 })
 at(960,540,1+.73*ease(b,22.7,23.68),0,ease(b,22,22.56)*(1-ease(b,24.08,24.64)),()=>{
 txt('В одной студии',0,0,46,m>.47?ink:white,600)
 })
 for(let i=0;i<4;i++){let p=lin(b,22.61+i*.25,23.89+i*.25);if(p<=0||p>=1)continue
 at(960,540,1,2.4*p+i,sin(PI*p),()=>{let g=c.createLinearGradient(-360,0,360,0);g.addColorStop(0,'#1c25fb');g.addColorStop(1,'#44e3ff');ring(0,0,277+976*p*p,12+45*p,g)})}
}
// Minimum clearance measured against the actual rotated rectangle, in design px.
function clearance(button,card){
 const x=button.x-card.x,y=button.y-card.y
 const u=Math.abs(x*cos(card.a)+y*sin(card.a)),v=Math.abs(y*cos(card.a)-x*sin(card.a))
 return Math.hypot(Math.max(0,u-card.w),Math.max(0,v-card.h))-button.r
}
function layout(b,j,legacy=false){
 const focus=ease(b,29.73,31.64),spin=ease(b,32,35.6),exit=ease(b,36,37.42)
 const z=1+1.23*focus+.29*ease(b,34.94,35.88)
 const button={x:960+484*(1-focus),y:540+77*(1-focus)-825*ease(b,36.1,36.89),r:49*z*(1-.18*gauss((b-32)/.14)-.2*gauss((b-36)/.19))}
 const theta=T*j/20+spin*T*.88,v=out(b,32.01+j*.029,33.52+j*.019)
 const scale=v*(1+.18*spin),w=208*scale,h=136*scale
 const tilt=lerp(.96,.24,spin)+.081*sin(j*12),a=theta+tilt
 const projection=w*Math.abs(cos(tilt))+h*Math.abs(sin(tilt))
 const radius=legacy?lerp(15,393+43*sin(j*3),v)+192*ease(b,34.4,35.95)+1030*exit:
  button.r+36+projection+v*(22+20*sin(j*3))+151*ease(b,34.4,35.95)+1290*exit
 const card={x:960+cos(theta)*radius,y:(legacy?540:button.y)+sin(theta)*radius,w,h,a,scale,opacity:v*(1-exit)}
 return {button,card}
}

function scene(b){
 let focus=ease(b,29.73,31.64),cx=1444,cy=617,hit=gauss((b-32)/.14),press=gauss((b-36)/.19)
 let z=1+1.23*focus+.29*ease(b,34.94,35.88)
 at(0,0,1,0,ease(b,24.05,24.44),()=>{
 let iris=ease(b,24.05,25.18)
 c.beginPath();c.arc(960,540,1120*iris,0,T);c.clip()
 photo(2,-48-(b-25)*4,-48,2100,1181,.66)
 tint(0,0,W,H,'#b3dfff66','#ffffff33')
 glow(960,530,1450,'#fafcff',.6)
 glow(960,540,1270,'#a4faff',.95*(1-ease(b,25,26.5)))
 at(960+(cx-960)*(1-focus),540+(cy-540)*(1-focus),z,0,1,()=>{
 c.translate(-cx,-cy)
 let fade=ease(b,24.87,25.53)*(1-ease(b,31.98,32.53))
 at(0,0,1,0,fade,()=>{
 let words=['Что','снимем','в','AIS?'],left=640
 c.font='600 76px Inter';let widths=words.map(w=>c.measureText(w).width);left=960-(widths.reduce((x,y)=>x+y)+57)/2
 words.forEach((s,i)=>{let v=out(b,24.86+i*.21,25.62+i*.21)*(1-ease(b,29.24,30.23));at(left,405+30*(1-v),1,0,v,()=>txt(s,0,0,76,ink,600,'left'));left+=widths[i]+19})
 c.shadowColor='#12427f44';c.shadowBlur=54;c.shadowOffsetY=16;box(414,549,1092,136,68,'#ffffffef');c.shadowColor='#00000000'
 line(455,617,491,617,ink,3);line(473,599,473,635,ink,3)
 let prompt='Покажи, как рождается идея',typed=prompt.slice(0,Math.floor(prompt.length*lin(b,26.3,29.16)))
 txt(typed,531,617,33,'#29324e',400,'left')
 let ix=535+c.measureText(typed).width;if(b<29.88)line(ix,597,ix,637,blue,3)
 txt('16 : 9',1220,617,27,'#525e77')
 at(1334,617,1,0,1,()=>{path('M-16 0A16 16 0 0 0 16 0M0 16V23M-7 23H7M-8 0V-12A8 8 0 0 1 8 -12V0A8 8 0 0 1 -8 0','#475571',2.5)})
 })
 })
 let spin=ease(b,32,35.6),exit=ease(b,36,37.42)
 for(let j=0;j<20;j++){
 const {card,button}=layout(b,j)
 if(card.opacity>.0001&&clearance(button,card)<35.99)throw Error('card occludes button')
 at(card.x,card.y,card.scale,card.a,card.opacity,()=>{
 c.shadowColor='#05133655';c.shadowBlur=28;box(-208,-136,416,272,17,'#162343');c.shadowColor='#0000';c.clip()
 photo((j*7)%4,-208,-136,416,272,.1+(j%8)/10)
 tint(-208,-136,416,272,'#102b4d21','#000d2677');c.lineWidth=3;c.strokeStyle='#ffffff77';c.stroke()
 txt('0'+(j%8+1),-176,-95,23,white,600,'left')
 txt(['Лето','Полдень','Волна','Высота','Земля'][j%5],-176,85,41,white,600,'left')
 })
 }
 const {x:X,y:Y,r:br}=layout(b,0).button
 at(X,Y,br/49,T*spin,ease(b,25.13,25.62),()=>{
 glow(0,0,86,'#3261fa',.38);let lacquer=c.createLinearGradient(0,-49,0,49);lacquer.addColorStop(0,'#5586ff');lacquer.addColorStop(1,'#1531e1');dot(0,0,49,lacquer);ring(0,0,48,1.3,'#e1ebff74')
 at(0,7*ease(b,35.07,35.77),1,0,1,()=>path('M0 22V-20M-19 -1L0 -20L19 -1','white',4.6))
 })
 for(let t of [32,36]){let v=lin(b,t,t+.65);if(v>0&&v<1)at(X,Y,1,0,1-v,()=>ring(0,0,108+v*173,4,'#ffffff'))}
 let cursor=ease(b,30.73,31.95)
 at(1450-454*cursor,995-418*cursor,1-.13*hit,0,cursor*(1-ease(b,32.05,32.44)),()=>{let p=new Path2D('M0 0L12 55L23 38L36 58L46 51L33 32L55 29Z');c.fillStyle='white';c.fill(p);c.strokeStyle=ink;c.lineWidth=2;c.stroke(p)})
 glow(960,540,1560,'#ffffff',ease(b,36,37.16))
 })
}
const code=[
'from ais import Scene, Cube','','def render_scene():','    scene = Scene()','    sky = scene.light("dawn")','    cube = Cube(size=2)','    cube.material = "glass"','    scene.add(cube)','    scene.render(cueb)','    scene.export("film.mp4")','','render_scene()']
const corrected='    scene.render(cube)'
function editor(b){
 let show=ease(b,38.4,39.46),zoom=ease(b,42.01,43.46)*(1-ease(b,46.13,47.79)),pass=ease(b,46,46.88),done=ease(b,48.84,49.57),progress=lin(b,46.84,49.17)
 let sc=.9+.1*show+.52*zoom,dx=960-960*sc+431*zoom,dy=540-540*sc-38*zoom+140*(1-show)
 at(0,0,1,0,ease(b,38.32,38.81),()=>{
 let wipe=ease(b,38.38,39.46)
 c.beginPath();c.roundRect(960-337-665*wipe,540-78-496*wipe,674+1330*wipe,156+992*wipe,36*(1-wipe));c.clip()
 photo(1,-80+3*(b-38),-36,2070,1164)
 rect(0,0,W,H,'#841634'+Math.round(zoom*208).toString(16).padStart(2,'0'))
 at(dx,dy,sc,0,1,()=>{
 c.shadowColor='#06132177';c.shadowBlur=62;box(187,103,1546,874,27,'#0c1020');c.shadowColor='#0000'
 c.save();c.clip();tint(187,103,1546,874,'#151c32','#0e1326');rect(187,103,1546,88,'#20283c');rect(1112,191,621,786,'#0a0e1c');c.restore()
 c.strokeStyle='#ffffff39';c.lineWidth=2;c.stroke()
 for(let i=0;i<3;i++)dot(227+26*i,147,7,['#fc6860','#ffcb50','#5bd593'][i])
 txt('AIS    /    Сборка сцены',359,148,24,'#c9d6f1',500,'left')
 txt('scene.py',985,148,23,'#9babc7');line(187,191,1733,191,'#2b3349')
 line(1112,191,1112,977,'#272e48')
 const mono='"DejaVu Sans Mono"'
 for(let i=0;i<code.length;i++){
 let y=255+i*54,v=lin(b,39.66+i*.172,40.16+i*.172),verify=out(b,42.51+i*.13,42.87+i*.13)
 txt(String(i+1).padStart(2,'0'),250,y,20,'#627294',400)
 if(!code[i]||(i===2&&b<40.26))continue
 let error=i===8,good=error?pass:1,span=726*verify*(1-ease(b,48.3,49.36))
 if(span>0){box(303,y-24,span,48,6,error?'#881f41':'#133d39');if(error)box(303,y-24,span*pass,48,6,'#145144');rect(303,y-21,3,42,error&&pass<.98?'#ff477a':'#42db9a')}
 if(verify)at(1057,y,.72+.28*verify,0,verify,()=>{
 if(error&&b<46.84)path('M-8 -8L8 8M-8 8L8 -8','#ff607e',3.6)
 else path('M-10 0L-3 7L11 -9','#68f4a8',3.5)})
 if(i===2)v=1;let count=Math.floor(code[i].length*v),pos=Math.floor(lin(b,44,46)*corrected.length)
 for(let j=0;j<count;j++){
 let x=325+j*16.26,fix=error&&b>=44&&b<46&&j===pos
 let letter=fix?'/*#><$'[Math.floor(b*61)%6]:error&&j<pos?corrected[j]:code[i][j]
 if(error&&b>=44&&b<46&&(fix||j===pos-1)){glow(x+7,y,45,'#ffcddd',.6);rect(x,y-18,16,36,fix?'white':'#ffffff52')}
 let col=fix?ink:error&&j<pos?'#8ff5b3':error?'#ffced9':j<code[i].indexOf(' ')?'#ec86cd':/[()=.:]/.test(letter)?'#89ddff':code[i].slice(0,j).split('"').length%2===0?'#d8ea8b':'#dce4ff'
 txt(letter,x,y,27,col,400,'left',mono)
 }
 }
 txt('ПРЕДПРОСМОТР',1424,249,21,'#9baaC7',600)
 at(1424,554,1,0,ease(b,41.1,42),()=>{
 glow(0,0,304,b<46.84?'#ff2255':'#3268ff',.27);glow(0,88,219,'#654afd',progress*.25)
 if(b<46.84){let p=1+.07*sin(b*6);at(0,-29,p,0,1,()=>path('M0 -95L96 -47V55L0 105L-96 55V-47ZM-96 -47L0 4L96 -47M0 4V105','#ff4e70',4));txt('ERROR',0,144,36,'#ff5779',700)}

 else{
 let a=.67+(b-49.2)*.39,pts=[]
 const size=.69+.31*ease(b,48.55,49.57)
 at(0,-12,size,0,1,()=>{
 for(let y of [-1,1])for(let x of [-1,1])for(let z of [-1,1]){
 let X=x*cos(a)-z*sin(a),Z=z*cos(a)+x*sin(a);pts.push([X*120,(y*.9+Z*.42)*120,Z*.9-y*.42])}
 let faces=[[0,1,3,2],[4,5,7,6],[0,2,6,4],[1,3,7,5],[0,1,5,4],[2,3,7,6]]
 faces.map((p,i)=>({p,i,z:p.reduce((s,j)=>s+pts[j][2],0)})).sort((a,b)=>a.z-b.z).forEach(({p,i})=>{
 let g=c.createLinearGradient(-50,-150,60,184);g.addColorStop(0,['#64f5ff','#b3f7ff','#3daaff','#4052ff','#3854ff','#699fff'][i]);g.addColorStop(1,['#377eff','#355eff','#532ae0','#611be2','#952cff','#5337cc'][i]);c.fillStyle=g;c.beginPath();p.forEach(k=>c.lineTo(pts[k][0],pts[k][1]));c.closePath()
 c.save();c.clip();let level=180-progress*370;c.fillRect(-240,level,480,400)
 let light=c.createLinearGradient(-220,-160,190,170),q=.25+.43*ease(b,47,50.43)
 light.addColorStop(0,'#ffffff00');light.addColorStop(q-.1,'#ffffff00');light.addColorStop(q,'#ffffff40');light.addColorStop(q+.14,'#ffffff00')
 c.fillStyle=light;c.fillRect(-240,level,480,400);c.fillStyle='#aaeaff';c.fillRect(-240,level,480,2.4);c.restore()
 c.strokeStyle='#b8faff99';c.lineWidth=2;c.stroke()})
 })
 box(-165,208,330,6,3,'#33425d')
 if(progress>0)box(-165,208,330*progress,6,3,'#7acaff')
 txt(Math.round(progress*100)+'%',0,252,28,'#c8d6ff',500)
 }
 })
 })
 })
 if(b<40.26){
 const words=['За','секунды'],targets=['def','render_scene():']
 c.font='600 102px Inter'
 const widths=words.map(w=>c.measureText(w).width),gap=31
 let left=960-(widths[0]+widths[1]+gap)/2
 for(let i=0;i<2;i++){
  const start=left,w=widths[i],move=ease(b,38.76+.12*i,39.92+.12*i)
  const targetX=dx+sc*(325+i*4*16.26),targetW=sc*targets[i].length*16.26
  const x=lerp(start,targetX,move),y=lerp(540,dy+363*sc,move)
  const width=lerp(w,targetW,move),height=lerp(117,36*sc,move)
  const fill=ease(b,38.12+i*.07,38.48+i*.07)*(1-ease(b,40,40.25))
  at(x,y,1,0,fill,()=>box(-6,-height/2,width+12,height,4,'#ff73af'))
  let cursor=0
  for(let j=0;j<words[i].length;j++){
   let k=out(b,36.59+(j+3*i)*.068,37.17+(j+3*i)*.068)
   let letter=words[i][j]
   at(x+cursor*width/w,y+66*(1-k),width/w,0,k*(1-ease(b,38.5,38.87)),()=>txt(letter,0,0,102,ink,600,'left'))
   c.font='600 102px Inter';cursor+=c.measureText(letter).width
  }
  at(x,y,width/targetW,0,ease(b,39.44+.14*i,39.91+.14*i),()=>{
   txt(targets[i],0,0,27*sc,b<40.11?ink:i?'#dce4ff':'#ec86cd',400,'left','"DejaVu Sans Mono"')
  })
  left+=w+gap
 }
 }
}
function field(b){
 let wipe=ease(b,62.66,64),drift=lin(b,63,72)
 at(1920*(1-wipe),0,1,0,1,()=>{
 photo(0,-82*drift,-40*drift,W+130*drift,H+73*drift)
 let g=c.createLinearGradient(0,0,0,960);g.addColorStop(0,'#08245100');g.addColorStop(.55,'rgba('+[lerp(195,8,ease(b,67.8,68.6)),lerp(232,39,ease(b,67.8,68.6)),lerp(252,124,ease(b,67.8,68.6))].map(Math.round).join(',')+',.37)');g.addColorStop(1,'#05266b00');rect(0,0,W,H,g)
 let s=b<65.41?'эскиза':b<66.7?'сцены':'премьеры',v=out(b,b<65.41?64.16:b<66.7?65.41:66.7,b<65.41?64.74:b<66.7?65.98:67.25)
 at(960,482,1,0,ease(b,64.04,64.52)*(1-ease(b,67.87,68.25)),()=>{
 c.shadowColor='#153d773f';c.shadowBlur=12;txt('От идеи до',-5,0,76,white,600,'right')
 at(19,26*(1-v),1,0,v,()=>txt(s,0,0,76,'#001958',700,'left'))
 })
 let enter=out(b,67.99,68.91)
 at(960,419,enter,0,enter,()=>{
 at(0,-50,1,PI*(1-enter),1,()=>{for(let i=0;i<6;i++)at(0,0,1,i*T/6,1,()=>path('M0 -21 Q46 -33 32 -80',white,14))})
 txt('AIS',0,107,115,white,700)})
 let slogan='Вся студия в одном месте',letters=Array.from(slogan)
 c.font='500 40px Inter';let widths=letters.map(s=>c.measureText(s).width),left=960-widths.reduce((x,y)=>x+y)/2
 letters.forEach((s,i)=>{let a=out(b,69.05+.048*i,69.49+.048*i)
 at(left,655+13*(1-a),1,0,a,()=>txt(s,0,0,40,white,500,'left'));left+=widths[i]})
 })
}
function draw(t){let b=t/.625;c.reset();c.lineJoin='round';c.lineCap='round';rect(0,0,W,H,ink)
 if(b<24.5){glow(990+336*sin(b*.35),490+147*cos(.4*b),1190,'#18357b',.26);glow(340,960,700,'#225aaa',.09);if(b<10.1)intro(b);if(b>8.48)net(b)}
 if(b>22&&b<25.3)portal(b)
 if(b>24&&b<39.74)scene(b)
 if(b>36.58&&b<51.57)editor(b)
 if(b>50.24&&b<51.61)glow(1424,542,760,'#79daff',.55*gauss((b-50.84)/.29))
 if(b>50.64&&b<64.04)at(-W*ease(b,62.66,64),0,1,0,1,()=>tree(b-28+.52*ease(b,51.25,54.1)-.52*ease(b,59,62.66)))
 if(b>62.66)field(b)
}
async function render(){if(process.argv.length>2){let frames=process.argv.slice(2).map(Number),sheet=createCanvas(1200,225*Math.ceil(frames.length/3)),g=sheet.getContext('2d');frames.forEach((b,i)=>{draw(b*.625);g.drawImage(canvas,i%3*400,225*Math.floor(i/3),400,225)});require('fs').writeFileSync('tree-preview.jpg',sheet.toBuffer('image/jpeg',89));return}
for(let f=0;f<1350;f++){draw(f/30);if(!process.stdout.write(canvas.data()))await require('events').once(process.stdout,'drain')}}
require("@napi-rs/canvas").loadImage("generated_images/"+fs.readdirSync("generated_images")[0]).then(pic=>{atlas=pic;return render()})
