// Procedural Foley only. Frame numbers are on the AIS 30 fps timeline.
export function sound(plan,keyboardOnly=false){
 const rate=48000;
 const wave=new Float32Array(Math.round(rate*plan.frames/plan.fps));
 let seed=505;
 function noise(){seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/2147483648-1}
 function cue(frame,length,hz,volume,kind="tap",pan=0){
  const first=Math.round(frame*rate/plan.fps),samples=Math.round(length*rate);
  let prev=0,phase=0;
  for(let n=0;n<samples&&n+first<wave.length;n++){
   const t=n/rate,x=t/length;
   prev+=((kind==="air"?.05:.28)+.025*Math.cos(x*6))*(noise()-prev);
   phase+=Math.PI*2*hz*(1+pan*x+(kind==="tap"?2.1:0)*Math.exp(-t*79))/rate;
   const hit=Math.sin(phase)+.23*Math.sin(phase*2.005)+.06*Math.sin(phase*3.11);
   const env=kind==="air"?Math.sin(Math.PI*x)**2:Math.min(t*330,1)*Math.exp(-x*6.2)*(1-x);
   wave[first+n]+=volume*env*(kind==="air"?prev:kind==="tap"?.7*hit+.8*prev:hit)
  }
 }
 for(const {frame,kind} of plan.keyboard??[]){
  if(!Number.isInteger(frame)||frame<0||frame>=plan.frames)throw Error("Invalid key contact");
  const hz={type:780,press:380,repair:920,accept:1260}[kind];
  if(!hz)throw Error("Invalid key cue");
  if(plan.motion){
   const start=Math.round(frame*rate/plan.fps),pitch=330+noise()*62;
   for(let j=0;j<2880&&start+j<wave.length;j++){
    const t=j/rate;
    const snap=noise()*Math.exp(-t*570);
    const body=Math.sin(6.283*pitch*t)*Math.exp(-t*112);
    const release=t>.027?noise()*Math.exp(-490*(t-.027)):0;
    wave[start+j]+=(kind==="press"?1.3:1)*(.31*snap+.11*body+.105*release);
   }
   continue
  }
  cue(frame,.048,hz+noise()*48,kind==="press"?.19:.115);
  cue(frame+.56,.023,hz*.57,.048);
 }
 if(!keyboardOnly){
 for(const shot of plan.shots){
  cue(shot.start,.65,95,.32,"tap",-.58);
  if(shot.start>0)cue(shot.start-14,.77,0,.24,"air")
 }
 for(let i=0;i<(plan.keyboard?18:38);i++)cue(i<18?i*1.72+6:381+2*(i-18),.068,490+noise()*163,.12);
 for(const frame of [43,90,120,165,175,185,196,207,219,272,310,349,423,434,447,492,607,640,746,766,787,806,867,887]){
  cue(frame,.68,710+noise()*190,.064,"ping",.012);
  cue(frame,.25,149,.13)
 }
 for(let i=0;i<12;i++){
  cue(438+i*2.3,.148,370+30*i,.066);
  cue(530+i*6.4,.131,330+17*i,.061);
  cue(695+i*8,.084,347+noise()*130,.072)
 }
 cue(285,2.1,0,.39,"air");cue(301,1.3,146,.115,"ping",1.3);
 cue(376,3.8,0,.26,"air");cue(443,2.3,0,.48,"air");
 cue(553,2.2,0,.19,"air");cue(571,.37,149,.19,"ping",-.31);
 cue(769,2.4,0,.34,"air");cue(850,3.4,0,.24,"air");
 cue(869,2.6,522,.09,"ping",.002);
 }
 const wav=Buffer.alloc(44+wave.length*2);
 wav.write("RIFF",0);wav.writeUInt32LE(wav.length-8,4);wav.write("WAVEfmt ",8);
 wav.writeUInt32LE(16,16);wav.writeUInt16LE(1,20);wav.writeUInt16LE(1,22);
 wav.writeUInt32LE(rate,24);wav.writeUInt32LE(rate*2,28);wav.writeUInt16LE(2,32);
 wav.writeUInt16LE(16,34);wav.write("data",36);wav.writeUInt32LE(wave.length*2,40);
 for(let i=0;i<wave.length;i++)wav.writeInt16LE(Math.round(32767*Math.tanh(wave[i])),44+i*2);
 return wav
}
