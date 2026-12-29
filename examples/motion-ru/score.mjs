// Original score, no samples. Beat times come from the same clock as the animation.
import {sound as effects} from "./sound.mjs";
const TAU=Math.PI*2, sin=Math.sin;
// Offline instrumental review. Keep the same edit clock as the voice take.
export function motionScore(board,direction){
 const keyboard=AISStage.keyboard(board,true).slice();
 for(const f of [15,20,24,45,60,76,90,96,103,114,162,171,175,179,721,725,729,733,737,746]){
  keyboard.push({frame:board.outputFrame?.[f]??f,kind:f===103||f===746?"press":"type"});
 }
 return soundtrack({...direction.project,shots:direction.scenes,keyboard,motion:true},direction);
}
export function soundtrack(plan,brief){
 const sr=48000,frames=plan.frames,seconds=frames/plan.fps;
 const beat=60/brief.audio.bpm,start=brief.audio.offset/plan.fps;
 const n=Math.round(sr*seconds),mix=new Float32Array(n);
 const wav=effects(plan,!!plan.motion);
 const frequency=pitch=>440*2**((pitch-69)/12);
 let seed=33979;
 function voice(time,duration,pitch,gain,kind,attack=.012){
  const hz=frequency(pitch+(brief.audio.transpose??0)),k=Math.round(time*sr);
  let low=0;
  for(let i=0;i<duration*sr&&i+k<n;i++){
   const t=i/sr,ph=TAU*t*hz;
   const env=Math.min(1,t/attack)**2*Math.min(1,(duration-t)/Math.min(.2,duration*.43))**2;
   let v=0;
   if(kind==="keys")v=(sin(ph+1.12*Math.exp(-t*9)*sin(2*ph))+.23*sin(ph*2.002)+.085*sin(ph*3))*Math.exp(-2.24*t);
   if(kind==="pad")v=(sin(ph)+.48*sin(ph*1.004)+.37*sin(ph*.995))*.58*(1+.08*sin(4*t));
   if(kind==="bass")v=(sin(ph)+.31*sin(ph*2)+.11*sin(ph*3))*Math.exp(-2*t);
   if(kind==="kick")v=sin(TAU*(50*t+1.85*(1-Math.exp(-45*t))))*Math.exp(-12*t);
   if(kind==="air"){
    seed=(Math.imul(seed,1664525)+1013904223)>>>0;
    low+=.057*(seed/2147483648-1-low);v=low*Math.sin(Math.PI*t/duration)**2;
   }
   if(k+i>=0)mix[k+i]+=v*env*gain;
  }
 }
 const harmony=[
  [38,54,57,61,64],[37,52,57,59,64],[35,54,57,62,66],[31,50,54,57,59],
  [40,55,59,62,66],[42,54,57,61,64],[31,54,57,59,62],[33,52,57,59,64],
  [35,54,57,62,66],[31,50,54,57,59],[38,54,57,61,64],[33,52,57,59,64],
  [40,55,59,62,66],[31,54,57,59,62],[33,52,57,59,64],[38,54,57,61,64]];
 const motif=[[69,73,76,78],[76,73,71,69],[66,69,74,73],[71,69,66,62]];
 for(const [b,[root,...chord]] of harmony.entries()){
  const time=start+b*beat*4;
  const lift=b>=4&&b<14;
  chord.forEach((p,j)=>{
   voice(time+j*.024,beat*4.8,p,.038,"pad",.32);
   voice(time+.025*j,1.42,p,.041,"keys");
  });
  const rhythm=b===15?[0]:lift?[0,1.75,2.5]:[0,2];
  for(const a of rhythm)voice(time+a*beat,.74,root,.142,"bass",.023);
  if(plan.motion){
   for(const a of (b===14?[0,2]:[0,1,2,3])){
    const at=time+a*beat;
    voice(at,.36,30,a%2?.185:.29,"kick",.003);
    if(a%2)voice(at,.115,0,.33,"air",.002);
    voice(at+beat*.5,.063,0,.14,"air",.002);
   }
  }else if(b>0&&b<15)for(const a of lift?[0,1,2,3]:[0,2])voice(time+a*beat,.32,30,.19,"kick",.007);
  if(lift)for(const a of [1,3])voice(time+a*beat,.18,0,.114,"air");
  const notes=b===15?[74]:motif[b%4], offsets=[0,.75,1.5,2.75];
  notes.forEach((pitch,j)=>{
   if(b<2&&j%2)return;
   const t=time+beat*offsets[j];
   voice(t,b===15?2.36:.88,pitch,.078,"keys");
   voice(t+.375,.62,pitch,.019,"keys");
  })
 }
 for(const s of brief.scenes){
  const at=s.cue.frame/plan.fps;
  voice(at-.42,.51,0,.084,"air");
  voice(at,.92,harmony[Math.floor(s.cue.frame/plan.fps/beat/4)][4]+12,.067,"keys");
 }
 let filtered=0;
 for(let i=0;i<n;i++){
  filtered+=.12*(wav.readInt16LE(44+2*i)/32768-filtered);
  const x=mix[i]+(plan.motion?1.18*wav.readInt16LE(44+2*i)/32768:.18*filtered);
  const fade=Math.min(1,i/(.06*sr),(n-i)/(.84*sr));
  wav.writeInt16LE(Math.round(32767*Math.tanh(x*1.56)*fade),44+2*i)
 }
 return wav
}
