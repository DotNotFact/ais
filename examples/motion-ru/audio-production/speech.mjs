// Reviewing stress is separate from changing the words submitted to a TTS engine.
// Only use an approved reading for an exact line. The same spelling can mean
// different things even twice in one sentence.
const acute="\u0301";
const plain=s=>s.replaceAll(acute,"");
const known=new Map([
 "Сто́лько иде́й.","Эски́зов. Ду́блей.","Всё в ра́зных о́кнах.",
 "А е́сли собра́ть их вме́сте?","Опиши́те свой ро́лик.","Вы́берите стиль.",
 "Поста́вьте сце́ны в о́чередь.","Следи́те за сбо́ркой ка́дра.",
 "Гра́фика, му́зыка, го́лос.","Всё в одно́м прое́кте.","От пе́рвой иде́и до премье́ры."
].map(line=>[plain(line),line]));
const ambiguous=new Set(["замок","замка","замки","мука","атлас","плачу","стоит","все","уже","дороги","белки"]);
const tokens=s=>s.match(/[а-яё\u0301]+/giu)??[];

function checkReading(raw,reading,start){
 const reject=()=>{throw Error("Проверьте текст и ударения в реплике с кадра "+start)};
 if(typeof reading!=="string"||plain(raw)!==plain(reading))reject();
 const before=tokens(raw),after=tokens(reading);
 for(const list of [before,after])for(const word of list){
  if(/(?<![аеиоуыэюяё])\u0301/iu.test(word)||word.split(acute).length>2||
     (/ё/iu.test(word)&&/[аеиоуыэюя]\u0301/iu.test(word)))reject();
 }
 if(before.some((word,i)=>word.includes(acute)&&after[i]!==word))reject();
}

export function speechGuide(rows,overrides={}){
 if(!overrides||typeof overrides!=="object"||Array.isArray(overrides))throw Error("Ожидалась карта ударений");
 const unused=new Set(Object.keys(overrides));
 const result=rows.map(([text,start,end])=>{
  const reading=unused.delete(String(start))?overrides[start]:(known.get(text)??text);
  checkReading(text,reading,start);
  const warnings=[];
  for(const word of new Set(tokens(reading).map(w=>w.toLowerCase()))){
   if(word==="аис")warnings.push("Аис — одно слово. Сверьте произношение в начале и конце.");
   else if(ambiguous.has(word))warnings.push("Омограф «"+word+"». Уточните смысл и ударение.");
   else if(!known.has(text)&&!/[ё\u0301]/iu.test(word)&&(word.match(/[аеиоуыэюя]/giu)??[]).length>1)
    warnings.push("Проверьте ударение в слове «"+word+"».");
  }
  return {start,end,reading,note:warnings.join(" ")};
 });
 if(unused.size)throw Error("Карта ударений не совпадает с кадрами реплик");
 return result;
}
