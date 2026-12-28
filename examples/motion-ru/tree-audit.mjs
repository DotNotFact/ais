// Observe the actual canvas commands at full growth. Reconstruct the centre
// of the two edges of each tapered branch. Do not count leaf veins or bark.
export function treeProbe(ctx){
 const paths=[],original={};
 let points=[];
 for(const name of ["beginPath","moveTo","lineTo","fill","stroke"]){
  original[name]=ctx[name];
  ctx[name]=function(...args){
   if(name==="beginPath")points=[];
   if(name==="lineTo"||name==="moveTo")points.push(args);
   if(name==="stroke"&&ctx.strokeStyle==="#452e26"&&points.length===2)paths.push(points.slice());
   if(name==="fill"&&ctx.fillStyle==="#482f29"&&points.length===54){
    const distance=Math.hypot(points[0][0]-points[53][0],points[0][1]-points[53][1]);
    if(distance>6)paths.push(points.slice(0,27).map(([x,y],i)=>[(x+points[53-i][0])/2,(y+points[53-i][1])/2]));
   }
   return original[name].apply(this,args)
  }
 }
 return ()=>{Object.assign(ctx,original);return paths}
}

export function crossings(paths){
 const issues=[];
 const side=([x,y],[u,v],[p,q])=>(u-x)*(q-y)-(v-y)*(p-x);
 for(let i=0;i<paths.length;i++)for(let j=0;j<i;j++){
  const a=paths[i],b=paths[j];
  for(let m=1;m<a.length;m++)for(let n=1;n<b.length;n++){
   const p=a[m-1],q=a[m],r=b[n-1],s=b[n];
   if(side(p,q,r)*side(p,q,s)<-1e-6&&side(r,s,p)*side(r,s,q)<-1e-6)
    issues.push([i,j])
  }
 }
 return issues
}
