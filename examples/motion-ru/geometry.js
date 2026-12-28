// Same classic-script interface as scenes.js. All reported bounds use 1920 × 1080.
globalThis.filmGeometry=function(frame,width,scene,safe){
 const result={frame,scene:scene.id,labels:[],masks:[],issues:[],motion:{}};
 const stack=[],gap=scene.geometry.clearance,k=1920/width;
 function matrix(ctx){
  const {a,b,c,d,e,f}=ctx.getTransform();
  return [a,b,c,d,e,f].map(v=>v*k);
 }
 function push(ctx,name,shape,revealing=false){
  const transform=matrix(ctx);
  const [a,b,c,d,e,f]=transform,det=a*d-b*c;
  const [x,y,w,h]=shape;
  result.masks.push({name,shape,transform,revealing});
  // Inverse mapping keeps a rotated rectangle and a scaled circle exact.
  stack.push({name,revealing,contains([X,Y]){
   if(!det)return false;
   const dx=(d*(X-e)-c*(Y-f))/det-x,dy=(a*(Y-f)-b*(X-e))/det-y;
   const eps=1e-6;
   return h===undefined?Math.hypot(dx,dy)<=w+eps:
    dx>=-eps&&dy>=-eps&&dx<=w+eps&&dy<=h+eps;
  }});
 }
 function text(ctx,text,x,y,primary){
  const alpha=ctx.globalAlpha;
  if(!alpha)return;
  const m=ctx.measureText(text),[a,b,c,d,e,f]=matrix(ctx);
  const corners=[x-m.actualBoundingBoxLeft,x+m.actualBoundingBoxRight].flatMap(X=>
   [y-m.actualBoundingBoxAscent,y+m.actualBoundingBoxDescent].map(Y=>[a*X+c*Y+e,b*X+d*Y+f]));
  const xs=corners.map(p=>p[0]),ys=corners.map(p=>p[1]);
  const box=[Math.min(...xs),Math.min(...ys),Math.max(...xs),Math.max(...ys)];
  const [l,t,r,bottom]=box;
  if(l===r||t===bottom)return;
  const outside=margin=>l<margin||t<margin||r>1920-margin||bottom>1080-margin;
  const overflow=outside(0),clipped=stack.filter(mask=>!corners.every(mask.contains));
  const issue=(kind,extra)=>result.issues.push({kind,text,box,...extra});
  // Follow checkLabel's readability threshold for clearance. Record fades too.
  if(primary){
   if(overflow)issue("overflow");
   else if(alpha>=.7&&outside(safe))issue("safe");
   for(const mask of clipped)if(!mask.revealing)issue("mask",{mask:mask.name});
   for(const other of result.labels){
    if(!other.protected)continue;
    const [x0,y0,x1,y1]=other.box;
    const pad=Math.min(alpha,other.alpha)>=.7?gap:0;
    if(l<x1+pad&&t<y1+pad&&r>x0-pad&&bottom>y0-pad)
     issue("overlap",{other:other.text,otherBox:other.box});
   }
  }
  result.labels.push({text,box,alpha,protected:primary,overflow,clipped:clipped.map(m=>m.name)});
 }
 function layer(ctx,id,x=0,y=0,radius=0){
  const spec=scene.motion?.[id];
  if(!spec||frame<spec.from||frame>=spec.to)return;
  if(Object.hasOwn(result.motion,id))throw Error("Duplicate layer "+id);
  const [a,b,c,d,e,f]=matrix(ctx);
  result.motion[id]={parent:spec.parent??null,alpha:ctx.globalAlpha,
   matrix:[a,b,c,d,e+a*x+c*y,f+b*x+d*y],radius:radius*Math.hypot(a,b)};
 }
 return {result,text,layer,push,pop:()=>stack.pop()};
};
