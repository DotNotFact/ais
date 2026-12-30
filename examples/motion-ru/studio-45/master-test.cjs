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
// P2 finding 4: the two master files are ~90% duplicates, but the tests pin only
// the draw() dispatch (ais_timing.py) and tree fragments (ais_tree.py). Pin the
// rest with a token comparison (same tokenizer shape as ais_timing.draw_tokens):
//  A) SHA-256 of master.cjs tokens outside tree(): an unreviewed edit anywhere
//     else (intro/net/portal/scene/editor/field, helpers, render) fails here
//     until the pin is updated on purpose after review.
//  B) master-tree.cjs must equal master.cjs outside tree(), with exactly one
//     documented difference: the preview file name in render()
//     ('check.jpg' -> 'tree-preview.jpg'), so the candidate never overwrites
//     the reference preview.
const crypto=require('crypto')
function tokens(text){return text.match(/'[^']*'|[A-Za-z_$][\w$]*|\d*\.\d+|\d+|&&|=>|\S/g)||[]}
function outsideTree(source){
 const lines=source.split('\n')
 const start=lines.findIndex(l=>/^function tree\(/.test(l))
 const stop=lines.findIndex((l,i)=>i>start&&/^(const|function|async function|let) /.test(l))
 if(start<0||stop<=start)throw Error('tree() boundaries not found')
 return tokens(lines.slice(0,start).concat(lines.slice(stop)).join('\n'))
}
const base=outsideTree(s)
const pin='9aa39032fc5ab829d748302b7562373c59d7c5e9e4226b88ab279d80daa369ac'
const actual=crypto.createHash('sha256').update(base.join('\n')).digest('hex')
if(actual!==pin)throw Error('master.cjs changed outside tree(); review the edit, then update the pin in master-test.cjs: '+actual)
const candidate=outsideTree(fs.readFileSync('master-tree.cjs','utf8'))
if(candidate.length!==base.length)throw Error('master-tree.cjs token count differs outside tree()')
const diffs=[]
for(let i=0;i<base.length;i++)if(base[i]!==candidate[i])diffs.push([i,base[i],candidate[i]])
if(diffs.length!==1||diffs[0][1]!=="'check.jpg'"||diffs[0][2]!=="'tree-preview.jpg'")
 throw Error('unexpected master.cjs/master-tree.cjs differences outside tree(): '+JSON.stringify(diffs))
console.log({pinned:actual.slice(0,16),tokensOutsideTree:base.length,parityDiff:diffs[0][1]+' -> '+diffs[0][2]})
