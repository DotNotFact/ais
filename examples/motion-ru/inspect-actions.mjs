import {execFileSync} from "node:child_process";
import {pathToFileURL} from "node:url";
import {resolve} from "node:path";

// Decoded frames use the opening layout selected by the compiler.
export const samples=[59,61,65,106,125,133,145,155,165,193,221,268,269,270,284,430,435,441,799];
const bytes=samples.length*640*360*3;
export function inspect(rgb,layout="reference"){
 if(!["reference","campaign"].includes(layout))throw Error("Invalid opening layout");
 if(rgb.length!==bytes)throw Error("Incomplete frame samples");
 const px=(f,x,y)=>(samples.indexOf(f)*640*360+Math.floor(y/3)*640+Math.floor(x/3))*3;
 function count(f,x,y,w,h,match){
  let n=0;
  for(let j=y;j<y+h;j+=3)for(let i=x;i<x+w;i+=3){
   const a=px(f,i,j);if(match(rgb[a],rgb[a+1],rgb[a+2],i,j))n++;
  }
  return n
 }
 const light=(r,g,b)=>r>100&&g>100&&b>100;
 const blue=(r,g,b)=>b-r>115&&b-g>75;
 const signals={};
 const wide=layout==="campaign"?272:204;
 const minimum={};
 for(const sign of [-1,1]){
  const rail=960+sign*wide,tip=rail+sign*66;
  signals["rail-"+rail]=count(59,rail-5,90,12,340,(r,g,b)=>b>90&&g>60);
  signals["chevron-"+tip]=count(61,tip-25,515,50,50,light);
  minimum["rail-"+rail]=65;
  minimum["chevron-"+tip]=4;
 }
 signals.words=count(65,0,20,670,1020,light)+count(65,1250,20,660,1020,light);
 // The left word must survive the trailing edge of the red wipe on dark ink.
 signals.wipeText=count(106,710,508,230,64,(r,g,b)=>Math.min(r,g,b)>155);
 // Before docking (134), the moving end is a white stroke, not a blue node.
 for(const [f,x] of [[125,800],[133,1530]]){
  signals["wave-"+f]=count(f,x-240,460,270,160,light);
  signals["crest-"+f]=count(f,210,448,x-450,184,(r,g,b,i,j)=>Math.abs(j-540)>25&&light(r,g,b));
  minimum["crest-"+f]=15;
  const beyond=count(f,x+65,460,240,160,light);
  signals["tip-"+f]=beyond<8&&count(f,x-55,525,85,30,light)>=5?1:0;
  minimum["tip-"+f]=1;
 }
 // Check the camera handoff, including the trace behind the moving junction.
 for(const [f,x] of [[145,1166],[155,674],[165,377]])
  signals["pan-"+f]=count(f,x-80,480,160,120,blue);
 signals.oscillation=count(145,390,464,480,152,(r,g,b,x,y)=>Math.abs(y-540)>28&&light(r,g,b));
 // During pair close-ups the hub leaves the shot. Follow the visible cable
 // into the lower-left icon, then the upper-right icon on the pull-back.
 signals["feed-193"]=count(193,265,695,240,240,light);
 signals["feed-221"]=count(221,1170,180,355,240,light);
 for(const f of [268,269,270])signals["trail-"+f]=count(f,504,84,912,912,
  (r,g,b,x,y)=>Math.abs(Math.hypot(x-960,y-540)-411)<42&&b-r>45&&b>120);
 signals.star=count(284,893,342,132,129,(r,g,b)=>r>180&&g>180&&b>180);
 const button=f=>count(f,810,395,300,300,blue);
 signals.compression=button(430)-button(435);
 signals.ripple=count(441,570,80,900,450,(r,g,b,x,y)=>Math.abs(Math.hypot(x-970,y-540)-360)<65&&b-r>50&&b-g>24);
 signals.branches=count(799,600,90,950,900,(r,g,b)=>r<110&&g<90&&b<90);
 Object.assign(minimum,{words:100,"wave-125":50,"wave-133":50,star:100,compression:200,ripple:50,branches:500});
 Object.assign(minimum,{"pan-145":50,"pan-155":50,"pan-165":50,oscillation:25});
 for(const f of [268,269,270])minimum["trail-"+f]=600;
 minimum.wipeText=45;
 minimum["feed-193"]=45;minimum["feed-221"]=45;
 return {signals,missing:Object.keys(minimum).filter(k=>!(signals[k]>=minimum[k]))}
}
if(process.argv[1]&&pathToFileURL(resolve(process.argv[1])).href===import.meta.url){
 const timeline=JSON.parse(process.argv[3]??"[]");
 const points=samples.map(f=>timeline[f]??f);
 if(points.some((f,i)=>!Number.isInteger(f)||Math.abs(f-samples[i])>5||(i&&f<=points[i-1])))throw Error("Invalid probe mapping");
 const data=execFileSync("ffmpeg",["-v","error","-xerror","-i",process.argv[2],"-frames:v",String(samples.length),"-vf","select='"+points.map(f=>"eq(n,"+f+")").join("+")+"',scale=640:360","-fps_mode","passthrough","-pix_fmt","rgb24","-f","rawvideo","pipe:1"],{maxBuffer:bytes+65536});
 const result=inspect(data,process.argv[4]);
 console.log(JSON.stringify(result));
 if(result.missing.length)process.exitCode=2;
}
