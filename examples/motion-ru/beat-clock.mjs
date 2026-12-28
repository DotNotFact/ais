// The edit stays on the project clock. Interpolate the original animation
// between measured contacts, never across shot boundaries.
export function synchronize(board,bass){
 const {hitFrames:h,bpm}=bass??{};
 if(!Array.isArray(h)||h.length<9||!Number.isFinite(bpm)||bpm<60||bpm>200||
    h.some((v,i)=>!Number.isInteger(v)||v<0||v>=board.frames||(i&&v<=h[i-1])))
  throw Error("REWORK: missing reliable beat grid");
 const step=board.fps*60/bpm;
 if(h.some((v,i)=>i&&(v-h[i-1]<.82*step||Math.abs((v-h[i-1])/step-Math.round((v-h[i-1])/step))>.18)))
  throw Error("REWORK: irregular beat grid");
 const grid=h.map(at=>({at,kind:"bass"}));
 const measured=bass.offbeatFrames;
 if(measured!==undefined&&(!Array.isArray(measured)||measured.length!==h.length-1))
  throw Error("REWORK: incomplete offbeat grid");
 for(let i=1;i<h.length;i++){
  const gap=h[i]-h[i-1],margin=Math.round(gap/4);
  const at=measured===undefined?null:measured[i-1];
  if(at!==null&&(!Number.isInteger(at)||at<h[i-1]+margin||at>h[i]-margin))
   throw Error("REWORK: invalid offbeat");
  if(gap>=1.5*step)continue;
  grid.push({at:Math.round((h[i]+h[i-1])/2),kind:"offbeat",onset:at});
 }
 for(const sign of [-1,1]){
  const edge=sign<0?h[0]:h.at(-1);
  for(let n=1;n<board.frames;n++){
   const at=Math.round(edge+sign*n*step/2);
   if(at<0||at>=board.frames)break;
   grid.push({at,kind:"projected",whole:n%2===0});
  }
 }
 const original=board.clock;
 const knots=[],matches={};
 for(const {start,end} of board.shots){
  knots.push([start,start]);
  const actions=Object.values(original).filter(a=>a.contact>=start&&a.contact<end).sort((a,b)=>a.contact-b.contact);
  for(const [i,a] of actions.entries()){
   const [prev,out]=knots.at(-1),next=actions[i+1]?.contact??end-1;
   const fits=({at})=>at>out&&at<next&&Math.abs(at-a.contact)<=5&&
     (at-out)>=(a.contact-prev)*.55&&(at-out)<=(a.contact-prev)*1.6&&
     next-at>=(next-a.contact)*.55&&next-at<=(next-a.contact)*1.6;
   const safe=grid.filter(fits);
   const cost=g=>Math.abs(g.at-a.contact)+(g.kind==="offbeat"?1:0);
   const tick=a.object==="signature"?{at:a.contact,kind:"voice"}:
    safe.sort((a,b)=>cost(a)-cost(b))[0]??{at:a.contact,kind:"free"};
   // Refine only the chosen subdivision. A syncopation must not steal a bass hit.
   const pick=tick.kind==="offbeat"&&tick.onset!==null&&fits({at:tick.onset})?
    {at:tick.onset,kind:"attack"}:tick;
   knots.push([a.contact,pick.at]);
   matches[a.object]=pick.kind;
  }
  knots.push([end-1,end-1]);
 }
 const map=(n,axis)=>{
  const j=knots.findIndex(k=>k[axis]>=n);
  if(j<0)return board.frames;
  const b=knots[j],a=knots[j-1];
  if(b[axis]===n)return b[1-axis];
  return a[1-axis]+(n-a[axis])*(b[1-axis]-a[1-axis])/(b[axis]-a[axis]);
 };
 const toFrame=n=>Math.round(map(n,0));
 const clock={};
 for(const a of Object.values(original)){
  // Cards use output time. Only their accent follows the nearest beat.
  const fixed=a.object==="cards",contact=toFrame(a.contact);
  const begin=fixed?a.begin:Math.min(contact-1,toFrame(a.begin));
  const end=fixed?a.end:Math.max(contact+1,toFrame(a.end));
  clock[a.object]={object:a.object,begin,contact,end,beat:matches[a.object],
    proof:[begin,contact-1,contact,Math.min(end-1,contact+1),end-1]};
 }
 const pulseFrames=grid.filter(g=>g.kind==="bass"||g.whole).map(g=>g.at).sort((a,b)=>a-b);
 return {clock,pulseFrames,sourceClock:original,sourceFrame:Array.from({length:board.frames},(_,n)=>map(n,1)),
   outputFrame:Array.from({length:board.frames},(_,n)=>toFrame(n))};
}
