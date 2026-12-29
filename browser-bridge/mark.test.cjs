const test = require("node:test");
const assert = require("node:assert/strict");
test("mark a visible button, skip hidden controls and restore accessibility names",()=>{
 let click, clear;
 global.chrome={action:{onClicked:{addListener:f=>click=f}},scripting:{executeScript:({func})=>func()}};
 global.window={addEventListener:(event,f)=>clear=f,removeEventListener:()=>{}};
 const label=new Map();
 const button={innerText:"Next",title:"",getBoundingClientRect:()=>({left:10,top:20,width:100,height:20}),
 contains:n=>n===button,matches:()=>false,getAttribute:k=>label.get(k)??null,
 setAttribute:(k,v)=>label.set(k,v),removeAttribute:k=>label.delete(k)};
 const badges=[];
 global.document={querySelectorAll:()=>[button,{...button,contains:()=>false}],
 elementFromPoint:()=>button,createElement:()=>({style:{},setAttribute(){},remove(){badges.pop()}}),
 body:{append:n=>badges.push(n)}};
 require("./mark.js");
 click({id:1});
 assert.equal(label.get("aria-label"),"VO1 Next");
 assert.equal(badges.length,1);
 clear();
 assert.equal(label.size,0);
 assert.equal(badges.length,0);
});
