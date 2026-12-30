// Absolute frames in the 30 fps master. End is exclusive.
import "./staging.js";
const [cardStart,cardEnd]=AISStage.cardBounds();
const score={
 idea:[["text-between-lines",0,42,49],["vertical-pair",47,52,61],["chevrons",48,53,64],["word-group-one",54,58,65],["word-group-two",62,66,75]],
 question:[["word-group-three",75,80,89],["word-group-four",90,95,107],["slide-right",114,120,125],["wave-left-to-right",115,130,135]],
 network:[["wave-handoff",135,147,151],...Array.from({length:6},(_,i)=>["node-"+i,135+i,162+i*12,174+i*12]),["ring-assembly",241,259,270]],
 iris:[["star",271,278,312],["aperture",295,307,331],["wordmark",332,350,360]],
 prompt:[["input",376,398,413],["hover",414,426,431],["press",431,435,440],["ripple",435,442,458],["cards",cardStart,467,cardEnd]],
 build:[["editor",510,522,550]],
 check:[["focus",555,580,610],["preview-object",615,647,666]],
 tree:[["tree-labels",721,737,745],["trunk",746,757,763],["branches",757,780,795],["leaves-and-labels",776,797,829]],
 final:[["typography",844,879,935],["signature",935,945,968]]
};
export function masterClock(direction){
 const entries=direction.scenes.flatMap(s=>actionList(s).map(a=>[a.object,a]));
 const clock=Object.fromEntries(entries);
 if(Object.keys(clock).length!==entries.length)throw Error("Ambiguous clock");
 return clock;
}
export function actionList(scene,table=score){
 const ids=new Set();
 const events=table[scene.id];
 if(!events?.length)throw Error("Missing action list "+scene.id);
 return events.map(([object,begin,contact,end])=>{
  if(!object||ids.has(object)||![begin,contact,end].every(Number.isInteger)||
     !(scene.start<=begin&&begin<contact&&contact<end&&end<=scene.end))
   throw Error("Invalid action "+object);
  ids.add(object);
  return {object,begin,contact,end,proof:[begin,contact-1,contact,Math.min(end-1,contact+1),end-1]};
 });
}

// A chapter owns its frames. Cuts refer to neighbours without duplicating frames.
export function chapters(boards){
 let cursor=0;
 const fps=boards[0]?.project.fps;
 if(!fps)throw Error("No master clock");
 return boards.map((b,i)=>{
  if(b.project.fps!==fps||b.scenes.at(-1)?.end!==b.project.frames)throw Error("Clock mismatch");
  const start=cursor;
  const actions=b.scenes.flatMap(s=>actionList(s).map(a=>({...a,id:i+"/"+s.id+"/"+a.object,
   begin:start+a.begin,contact:start+a.contact,end:start+a.end,proof:a.proof.map(f=>start+f)})));
  cursor+=b.project.frames;
  return {start,end:cursor,seconds:start/fps,join:i?[start-1,start]:null,actions};
 });
}
