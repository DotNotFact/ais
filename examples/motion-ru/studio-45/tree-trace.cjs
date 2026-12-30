// Test only the bundled, trusted scene functions. No atlas, video encoder or audio.
const fs = require('node:fs')
const assert = require('node:assert/strict')
const {createCanvas, Path2D, GlobalFonts} = require('@napi-rs/canvas')
assert.ok(GlobalFonts.families.some(f=>f.family==='Inter'), 'Inter required for measuring label bounds')
const marker = 'const names='
// Conservative segment/box test. Expand the ink box by the stroke radius plus 1px.
function contact([x,y,X,Y,radius],l,r,u,d){
 const pad=radius+1
 l-=pad; r+=pad; u-=pad; d+=pad
 if(Math.max(x,X)<l||Math.min(x,X)>r||Math.max(y,Y)<u||Math.min(y,Y)>d)return false
 let first=0,last=1
 for(const [a,b,lo,hi] of [[x,X,l,r],[y,Y,u,d]]){
    if(a===b)continue
    const p=(lo-a)/(b-a),q=(hi-a)/(b-a)
    first=Math.max(first,Math.min(p,q))
    last=Math.min(last,Math.max(p,q))
 }
 return first<=last
}
assert.ok(contact([0,5,20,5,1],8,10,4,6))
assert.ok(!contact([0,1,20,1,1],8,10,4,6))
function trace(file) {
 const source = fs.readFileSync(file, 'utf8')
 const section = source.slice(source.indexOf(marker),source.indexOf('const fs=require'))
 const helpers = source.slice(source.indexOf('const {cos'),source.indexOf('const symbols='))
 assert.ok(section.includes('function tree(') && !section.includes('function photo('))
 const metrics = createCanvas(1,1).getContext('2d')
 const ops = {lines:[],labels:[]}
 const gradient = {addColorStop(){}}
 // Use canvas for transforms and font metrics only. Record paths and text instead of painting.
 const c = new Proxy(metrics,{
  get(target,k) {
   if(k==='moveTo')return (x,y)=>{ ops.start=[x,y] }
   if(k==='lineTo')return (x,y)=>{
     if(y<=60)return
     if(!ops.treeMatrix) ops.treeMatrix=target.getTransform()
     ops.lines.push([x,y,...ops.start,target.lineWidth])
   }
   if(k==='fillText')return (s,x,y)=>{
     if(target.fillStyle!=='#331f1d')return
     const m = target.getTransform(), t = target.measureText(s)
     const corners=[]
     for(const a of [x-t.actualBoundingBoxLeft,x+t.actualBoundingBoxRight])
      for(const b of [y-t.actualBoundingBoxAscent,y+t.actualBoundingBoxDescent])
       corners.push([m.a*a+m.c*b+m.e,m.b*a+m.d*b+m.f])
     ops.labels.push({s,corners,alpha:target.globalAlpha})
   }
   if(k==='createRadialGradient'||k==='createLinearGradient')return ()=>gradient
   if(['stroke','fill','fillRect','clip','moveTo','beginPath','arc','rect'].includes(k))return ()=>{}
   const value=target[k]
   return typeof value==='function'?value.bind(target):value
  },
  set(target,k,v){if(k!=='fillStyle'||typeof v==='string')target[k]=v;return true}
 })
 const run = new Function('c','Path2D','const W=1920,H=1080;'+helpers+'\n'+section+'\nreturn {tree,names,tips,ease}')(c,Path2D)
 let full=0, edge=Infinity, collisions=0, firstFull=null
 const early=new Set(), crossing=new Set()
 for(let f=950;f<1175;f++){
   ops.lines.length=0;ops.labels.length=0;ops.treeMatrix=null
   let b=f/18.75
   run.tree(b-28+.52*run.ease(b,51.25,54.1)-.52*run.ease(b,59,62.66))
   const boxes=[]
   const tr=ops.treeMatrix
   const wood=ops.lines.map(([x,y,a,b,w])=>[
     tr.a*x+tr.c*y+tr.e,tr.b*x+tr.d*y+tr.f,
     tr.a*a+tr.c*b+tr.e,tr.b*a+tr.d*b+tr.f,Math.hypot(tr.a,tr.b)*w/2])

   for(const {s,corners} of ops.labels) {
     const [,tx,ty]=run.tips[run.names.indexOf(s)]
     if(!ops.lines.some(([x,y])=>Math.hypot(x-tx,y-ty)<.01))early.add(s)
     const xs=corners.map(v=>v[0]),ys=corners.map(v=>v[1])
     const l=Math.min(...xs),r=Math.max(...xs),u=Math.min(...ys),d=Math.max(...ys)
     edge=Math.min(edge,l,u,1920-r,1080-d)
     for(const [a,b,c,e] of boxes) if(l<b && r>a && u<e && d>c)collisions++
     if(wood.some(segment=>contact(segment,l,r,u,d)))crossing.add(s)
     boxes.push([l,r,u,d])
   }
   if(ops.labels.length===30 && ops.labels.every(l=>l.alpha>=.9999) && run.tips.every(([,tx,ty])=>ops.lines.some(([x,y])=>Math.hypot(x-tx,y-ty)<.01))){
     full++
     if(firstFull===null)firstFull=f
   }
 }
 return {file,early:early.size, full, firstFull, edge, collisions,crossing:[...crossing]}
}
const old=trace('master.cjs'), candidate=trace('master-tree.cjs')
console.log(JSON.stringify({old,candidate},null,2))
assert.equal(old.early,30)
assert.equal(candidate.early,0)
assert.ok(candidate.edge>0 && candidate.collisions===0)
assert.ok(candidate.full>=78 && candidate.firstFull===1097)
assert.ok(old.crossing.includes('Бриф'))
assert.deepEqual(candidate.crossing,[])
