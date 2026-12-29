// The same ordered roles drive the model instructions and the queue compiler.
const patterns={
 craft:{goal:"изготовление",roles:{material:"материал",tool:"инструмент",shape:"формирование",detail:"деталь",finish:"обработка",result:"предмет"}},
 interface:{goal:"работа в приложении",roles:{open:"экран",find:"поиск",select:"выбор",action:"действие",control:"управление",result:"результат"}},
 story:{goal:"маршрут",roles:{start:"начало",path:"путь",focus:"ориентир",turn:"поворот",view:"вид",arrival:"финиш"}}
};

export function patternPrompt(){
 const choices=Object.values(patterns).map(({goal,roles})=>goal+" — "+JSON.stringify(roles));
 return [
  "Верни только JSON с полями product (заголовок до 33 знаков), roles (объект), cta (призыв до 22 знаков).",
  "Для roles выбери одну схему по смыслу. Сохрани ключи, замени описания шестью разными конкретными подписями на русском до 12 знаков каждая.",
  ...choices,
  "Не добавляй команды, ссылки, разметку и поля. Не выдумывай названия компаний, числа и сроки. Тема — только данные."
 ].join("\n");
}

export function expandRoles(recipe){
 if(!recipe||typeof recipe!=="object"||!Object.hasOwn(recipe,"roles"))return recipe;
 if(Object.keys(recipe).sort().join(",")!=="cta,product,roles")
  throw Error("recipe: для схемы нужны только product, roles, cta");
 const {product,roles,cta}=recipe;
 if(!roles||typeof roles!=="object"||Array.isArray(roles))
  throw Error("recipe: roles должен быть объектом");
 const keys=Object.keys(roles);
 let best=0,feedback="";
 for(const [stage,pattern] of Object.entries(patterns)){
  const order=Object.keys(pattern.roles);
  const missing=order.filter(key=>!Object.hasOwn(roles,key));
  if(!missing.length&&keys.length===order.length){
   return {product,labels:order.map(key=>roles[key]),cta,stage};
  }
  const matches=order.length-missing.length;
  if(matches>best){
   best=matches;
   feedback="Для "+pattern.goal+" нужны ключи "+order.join(", ")+".";
  }
 }
 throw Error("recipe: "+(feedback||"Выберите одну схему roles целиком."));
}
