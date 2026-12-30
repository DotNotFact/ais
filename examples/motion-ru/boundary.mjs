// Detect a one-frame excursion followed by a return to the same image.
// A persistent cut changes one side only. Measure each pixel before averaging.
export function boundary(bytes,step,end){
 const frames=bytes.length/step;
 if(!Number.isInteger(frames)||!Number.isInteger(end)||end<=0||end>=frames)
  throw RangeError("Invalid boundary "+end);
 let max=0,flash=0,at=null,blank=null;
 const contrast=f=>{
  let low=255,high=0;
  for(let i=f*step;i<(f+1)*step;i++){
   low=Math.min(low,bytes[i]);high=Math.max(high,bytes[i]);
  }
  return high-low;
 };
 for(let f=Math.max(1,end-3);f<=Math.min(frames-1,end+3);f++){
  let delta=0,returned=0;
  for(let i=f*step;i<(f+1)*step;i++){
   const before=bytes[i-step],now=bytes[i],after=bytes[i+step];
   delta+=Math.abs(now-before);
   if(f+1<frames&&Math.abs(before-after)<=12&&Math.abs(now-before)>=64&&Math.abs(now-after)>=64)
    returned++;
  }
  max=Math.max(max,delta/step);
  if(f+1<frames&&contrast(f)<=2&&contrast(f-1)>32&&contrast(f+1)>32)blank=f;
  if(returned/step>flash){flash=returned/step;at=f}
 }
 return {max,flash,at,blank};
}
