// Shared preflight for a director's brief. No external runtime dependencies.
import {readFileSync} from "node:fs";
import {pathToFileURL} from "node:url";
const check=(condition,label)=>{if(!condition)throw Error(label)};
const finite=x=>Number.isFinite(x);
const positive=x=>finite(x)&&x>0;
const int=x=>Number.isSafeInteger(x)&&x>=0;
const filled=s=>typeof s==="string"&&s.trim().length>1&&!/(?:\bTODO\b|TBD|etc\.|\[insert|заглушк|и т\. д\.|\.{3}|…)/i.test(s);
function text(obj,keys){
 for(const k of keys.split(" "))check(filled(obj[k]),"missing or placeholder: "+k)
}
export function validate(b){
 const {project:p,tokens:t,audio:a,scenes}=b;
 check(b.version===1&&Array.isArray(scenes)&&scenes.length>0,"brief version / scenes");
 text(p,"name message audience goal source approval ratio currency");
 check(["preview","release"].includes(p.production),"production");
 check(["script","art","animatic","final"].every(k=>int(p.rounds[k])),"review rounds");
 check(Array.isArray(p.reject)&&p.reject.length&&p.reject.every(filled),"reject list");
 check([p.width,p.height,p.fps,p.frames,p.safe,p.seed].every(int)&&p.fps>0&&p.frames>0&&2*p.safe<Math.min(p.width,p.height),"canvas");
 const [rw,rh]=p.ratio.split(":").map(Number);
 check(positive(rw)&&positive(rh)&&rw*p.height===rh*p.width,"aspect ratio");
 check(new Set(p.styleFrames).size>=Math.min(3,scenes.length)&&p.styleFrames.every(f=>int(f)&&f<p.frames),"style frames");
 check(p.ratePerSecond===null||positive(p.ratePerSecond),"rate");
 text(a,"track voice rights");
 check(positive(a.bpm)&&int(a.offset)&&a.offset<p.frames&&finite(a.targetLUFS)&&a.targetLUFS<0&&finite(a.peakLimit)&&a.peakLimit<0,"mix");
 if(p.production==="release"){
  check(b.clearance?.approved===true&&filled(b.clearance.evidence)&&filled(b.clearance.approver),"rights review");
  const required=new Set(["visual","font","music","effects",...(a.voice==="off"?[]:["voice"])]);
  for(const entry of b.clearance.assets??[]){
   text(entry,"kind source license evidence");
   check(entry.commercial===true&&(entry.kind!=="voice"||filled(entry.consent)),"asset rights");
   required.delete(entry.kind)
  }
  check(!required.size,"missing clearance: "+[...required]);
 }
 check(positive(t.stepMs)&&finite(t.grain)&&t.grain>=0&&t.grain<=.1&&filled(t.grade),"polish");
 for(const k of ["enter","exit","move","overshoot"]){
  const v=t.easing[k];check(Array.isArray(v)&&v.length===4&&v.every(finite)&&[v[0],v[2]].every(x=>x>=0&&x<=1),"curve "+k)
 }
 check(["stiffness","damping","mass"].every(k=>positive(t.spring[k])),"spring");
 const {outer,inner,padding}=t.radius;
 check([outer,inner,padding].every(int)&&inner===Math.max(0,outer-padding),"concentric radii");
 let cursor=0;const gestures=new Set(),ids=new Set(),beat=p.fps*60/a.bpm;
 function unique(id){check(filled(id)&&!ids.has(id),"missing or duplicate id");ids.add(id)}
 for(const [i,s] of scenes.entries()){
  unique(s.id);text(s,"intent focus");
  check(int(s.start)&&int(s.end)&&s.start===cursor&&s.end>s.start,"gap/overlap: "+s.id);
  text(s.geometry,"anchor");text(s.evidence,"criterion");
  check(positive(s.geometry.clearance)&&int(s.evidence.frame)&&s.evidence.frame>=s.start&&s.evidence.frame<s.end,"proof frame / clearance");
  cursor=s.end;
  const length=s.end-s.start,j=s.transition,q=s.cue;
  text(j,"purpose");text(q,"type");
  check(["hold","underline","point","orbit","iris","lens","push","seed","canopy","mask","match","cut","dissolve"].includes(j.kind),"transition");
  check(int(j.frames)&&j.frames<length&&(i===scenes.length-1?j.kind==="hold"&&j.frames===0:
    j.kind!=="hold"&&(j.frames>0||j.kind==="cut")),"transition duration");
    const required={iris:["outer","middle","pupil"],prompt:["zoom","spin","spread"],check:["sheetY","magnification"]};
    // Minimum proof windows for this composition, independent of the submitted plan.
    const layers={
      iris:{lens:[270,324],rim:[275,309,"lens"],inner:[303,321,"lens"]},
      prompt:{viewport:[389,430],fan:[438,487],submit:[438,479],
        ...Object.fromEntries([438,439,440,442,442,443,445,445,446,448,448,449].map((t,i)=>["card"+i,[t,481,"fan"]]))},
      check:{forest:[555,675],sheet:[555,675],cube:[633,668,"sheet"]}
    };
    for(const [id,[from,to,parent]] of Object.entries(layers[s.id]??{})){
      const m=s.motion?.[id];
      check(m&&m.from<=from&&m.to>=to&&m.parent===parent,"missing layer coverage "+id);
    }
    for(const [id,{from,to,parent}] of Object.entries(s.motion??{})){
      check(int(from)&&int(to)&&s.start<=from&&from+2<=to&&to<=s.end,"layer bounds "+id);
      if(parent!=null){
        const base=s.motion[parent];
        check(base&&base.parent==null&&parent!==id&&base.from<=from&&base.to>=to,"layer parent "+id);
      }
    }
    for(const name of required[s.id]??[])check(Array.isArray(s.tracks?.[name]),"missing track: "+s.id+"/"+name);
    for(const [name,keys] of Object.entries(s.tracks??{}))
      check(Array.isArray(keys)&&keys.length>=2&&keys.every((k,i)=>Array.isArray(k)&&k.length===2&&int(k[0])&&finite(k[1])&&k[0]>=s.start&&k[0]<s.end&&(!i||k[0]>keys[i-1][0])),"invalid track: "+s.id+"/"+name);
    if(s.lightHits)check(Array.isArray(s.lightHits)&&s.lightHits.every((t,i,v)=>int(t)&&t>s.start&&t<s.end-1&&(!i||t-v[i-1]>=15)),"invalid lighting cues: "+s.id);
    check(int(q.frame)&&q.frame>=s.start&&q.frame<s.end&&
    (a.pulseFrames?Array.isArray(a.pulseFrames)&&a.pulseFrames.includes(q.frame)&&
      a.pulseFrames.every((t,i,v)=>int(t)&&t<p.frames&&(!i?t===a.offset:
        t>v[i-1]&&Math.abs((t-v[i-1])/beat-Math.max(1,Math.round((t-v[i-1])/beat)))<=.18)):
      Math.abs(q.frame-(a.offset+Math.round((q.frame-a.offset)/beat)*beat))<=.5),"off beat: "+s.id);
  check(Array.isArray(s.layers)&&s.layers.some(x=>x.role==="hero"),"hero layer");
  const timing=new Set(),depth=new Set();
  for(const l of s.layers){
   unique(l.id);text(l,"asset");text(l.enter,"action");text(l.exit,"action");
   check(["hero","accent","background","label","media","container","cta"].includes(l.role)&&int(l.z)&&!depth.has(l.z),"layer order");
   const gesture=[l.enter.action,l.exit.action].map(a=>a.trim().toLowerCase()).join("/");
   check(!gestures.has(gesture),"reused gesture pair: "+l.id);
   gestures.add(gesture);
   depth.add(l.z);const x=l.enter,y=l.exit,h=l.hold;
   check(int(x.offset)&&[x.ms,y.ms].every(d=>int(d)&&d>0&&d%t.stepMs===0)&&
    y.ms<=x.ms&&x.offset+Math.round((x.ms+y.ms)*p.fps/1000)<length,"layer timing: "+l.id);
   check(["enter","overshoot","move"].includes(x.curve)&&["exit","move"].includes(y.curve),"easing");
   check(["drift","depth","breath","noise","light"].includes(h.motion)&&positive(h.px)&&h.px<=p.height*.03,"hold amplitude");
   timing.add(x.offset);
  }
  check(timing.size>=2,"unison: "+s.id)
 }
 check(cursor===p.frames,"total frames");
 return {scenes:scenes.length,frames:cursor,seconds:cursor/p.fps,estimate:p.ratePerSecond===null?null:
   {amount:Math.round(cursor/p.fps*p.ratePerSecond*100)/100,currency:p.currency},mode:p.production};
}
if(process.argv[1]&&import.meta.url===pathToFileURL(process.argv[1]).href){
 try{console.log(JSON.stringify(validate(JSON.parse(readFileSync(process.argv[2],"utf8")))))}
 catch(error){console.error("Brief rejected:",error.message.slice(0,160));process.exitCode=1}
}
