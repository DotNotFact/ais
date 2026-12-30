const fs=require('fs')
let s=fs.readFileSync('master.cjs','utf8')
eval(s.split('function at(')[0].split('\n').slice(1).join('\n')+s.slice(s.indexOf('function clearance('),s.indexOf('function scene('))+`
for(let legacy of [true,false]){
 let worst=Infinity,fail=new Set(),tested=0
 for(let f=0;f<1350;f++)for(let j=0;j<20;j++){
 let {button,card}=layout(f/18.75,j,legacy)
 if(card.opacity<=.0001)continue
 tested++
 let gap=clearance(button,card)
 worst=Math.min(worst,gap)
 if(gap<0)fail.add(f)
 }
 console.log({legacy,worst,frames:fail.size,tested})
 if(legacy?!fail.size:worst<35.99)throw Error('button clearance')
}`)
