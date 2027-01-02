'use strict';
// Only the checked catalogue result crosses into the editor. A list without
// coordinates is a note, never a second board or a source of extra units.
(function(root){
  const F=typeof module==='object'?require('./formation'):root.Formation;
  // Only originally empty, explicitly flagged coordinates are reversible
  // here. All other changes belong to the full roster editor.
  const repairable=new WeakMap();
  const integer=(n,low,high)=>Number.isInteger(n)&&n>=low&&n<=high;
  const id=value=>typeof value==='string'&&/^\d{1,12}$/.test(value);
  const text=(value,max)=>typeof value==='string'&&value.length<=max&&value.trim()&&
    !/[\p{Cc}\p{Cf}<>]|:\/\/|www\./iu.test(value);
  function check(ok,reason){
    if(!ok)throw new Error(reason);
  }
  function catalog(rows){
    const out=Object.create(null),seen=new Set();
    for(const row of rows){
      if(!id(row?.id))continue;
      if(seen.has(row.id))delete out[row.id];
      else if(text(row.name,48))out[row.id]=row;
      seen.add(row.id);
    }
    return out;
  }
  function read(data,db){
    check(Number.isSafeInteger(db?.set)&&db.set>0&&typeof db.version==='string'&&
      /^[\w.-]{1,48}$/.test(db.version)&&Array.isArray(db.heroes)&&Array.isArray(db.items),'请先同步当前赛季资料');
    check(data&&(!Object.hasOwn(data,'set')||data.set===db.set)&&
      (!Object.hasOwn(data,'version')||data.version===db.version),'赛季或版本已变化，请重新识别');
    check(text(data.title,40)&&/^[\p{L}\p{N} ·&/＋+（）()—-]+$/u.test(data.title),'请核对识别到的阵容名');
    check(Array.isArray(data.boards)&&integer(data.boards.length,1,3),'请只选择一套包含成型棋盘的阵容');
    const cards=catalog(db.heroes),items=catalog(db.items),boards=[null,null,null];
    for(const b of data.boards){
      check(integer(b?.index,0,2)&&!boards[b.index],'棋盘阶段不明确或重复');
      check(integer(b.level,1,10),'阶段启用等级应在 1 至 10 级之间');
      check(Array.isArray(b.slots)&&integer(b.slots.length,1,F.capacity),'请核对棋盘人数');
      const slots=Array.from(b.slots,slot=>{
        check(Array.isArray(slot)&&slot.length===5,'棋盘格资料不完整，请重新识别');
        const [hero,row,col,stars,gear]=slot;
        check(id(hero)&&cards[hero],'有弈子无法在本季资料中确认');
        check(integer(stars,0,3),'请核对弈子的目标星级');
        check(Array.isArray(gear)&&gear.length<=3&&Array.from(gear).every(i=>id(i)&&items[i]),
          '装备或归属无法核对，请重新识别');
        return {id:hero,name:cards[hero].name,row,col,stars,items:[...gear]};
      });
      const board={index:b.index,level:b.level,carry:b.carry,slots,population:slots.length,priority:[]};
      check(F.valid(board,b.index,cards,items),'有重复弈子、站位冲突或主 C 不在该阶段');
      const conflict=F.formError(db,board);
      check(!conflict,conflict);
      boards[b.index]=board;
    }
    const final=boards[2];
    check(final,'请提供带有后期成型棋盘的图片');
    const missing=data.unconfirmed??[],unconfirmed=[];
    check(Array.isArray(missing)&&missing.length<=F.capacity,'待核对的格子过多，请重新识别');
    for(const cell of missing){
      check(Array.isArray(cell)&&cell.length===2&&integer(cell[0],1,4)&&integer(cell[1],1,7)&&
        !F.at(final,...cell)&&!unconfirmed.some(([r,c])=>r===cell[0]&&c===cell[1]),'待核对的站位冲突，请重新识别');
      unconfirmed.push([...cell]);
    }
    const incomplete=data.incomplete===true||unconfirmed.length>0;
    const phases=boards.filter(Boolean);
    check(phases.every((b,i)=>!i||b.level>phases[i-1].level),'请核对各阶段的启用等级顺序');

    function lists(rows=[],early){
      const seen=new Set(),reason=early?'前期名单不完整或等级重复':'高人口名单不完整或等级重复';
      check(Array.isArray(rows)&&rows.length<=10,reason);
      return Array.from(rows,row=>{
        const level=row?.level,ids=row?.ids;
        check(integer(level,1,10)&&!seen.has(level)&&
          (early?level<Math.min(final.level,final.population):level>Math.max(final.level,final.population))&&
          Array.isArray(ids)&&ids.length===level&&new Set(ids).size===level&&
          Array.from(ids).every(i=>id(i)&&cards[i]),reason);
        seen.add(level);
        return {level,ids:[...ids]};
      }).sort((a,b)=>a.level-b.level);
    }
    const lineups=lists(data.lineups,true),extras=lists(data.extras,false);
    // Only show an add-on if the higher-level list contains the entire
    // previous team. A variant that swaps units must be read in full.
    let previous=final.slots.map(slot=>slot.id);
    const additions=[];
    for(const row of extras){
      if(final.level!==final.population||incomplete)break;
      if(!previous.every(id=>row.ids.includes(id)))break;
      const add=row.ids.filter(id=>!previous.includes(id));
      if(add.length>2)break;
      additions.push(row.level+' 级'+(additions.length?'再补':'补')+add.map(id=>cards[id].name).join('、'));
      previous=row.ids;
    }
    const names=row=>row.ids.map(i=>cards[i].name).join('、');
    const notes=[...lineups.map(row=>'前期 '+row.level+' 级 · '+names(row)),
      ...extras.map(row=>row.level+' 级备选 · '+names(row))].join('\n');
    check(notes.length<=800,'名单过长，请裁剪到一套阵容');
    const {warnings=[]}=data;
    check(Array.isArray(warnings)&&warnings.length<=20&&Array.from(warnings).every(s=>text(s,240)),
      '识别提示异常，请重新识别');
    const draft={set:db.set,version:db.version,title:data.title.trim(),boards,notes,additions,incomplete,unconfirmed,
      warnings:[...new Set(warnings)],lineups,extras};
    if(unconfirmed.length)repairable.set(draft,{cells:unconfirmed.map(cell=>[...cell]),extras});
    return draft;
  }
  function positions(draft){
    return (repairable.get(draft)?.cells||[]).map(cell=>[...cell]);
  }
  function correct(draft,index,hero,db){
    const cells=positions(draft);
    check(integer(index,0,cells.length-1)&&(hero===''||id(hero)),'请重新核对待补的位置和弈子');
    const [row,col]=cells[index];
    const boards=draft.boards.filter(Boolean).map(F.wire),final=boards.find(b=>b.index===2);
    final.slots=final.slots.filter(([,r,c])=>r!==row||c!==col);
    if(hero)final.slots.push([hero,row,col,0,[]]);
    const unconfirmed=cells.filter(([r,c])=>!final.slots.some(([,y,x])=>y===r&&x===c));
    // A hand-filled board can exceed its activation level. Hide conflicting
    // higher-level notes until that edit is undone, never shift their levels.
    const original=repairable.get(draft);
    const extras=original.extras.filter(row=>row.level>final.slots.length);
    const checked=read({...draft,boards,unconfirmed,extras,incomplete:true},db);
    repairable.set(checked,original);
    return checked;
  }
  const api={read,positions,correct};
  if(typeof module==='object')module.exports=api;else root.PosterDraft=api;
})(globalThis);
