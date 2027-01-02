'use strict';
// Match-local evidence, never a source of rival counts or shop requests.
// Each sample replaces a board. Nothing here identifies a player by their
// roster, by rank or by an image fingerprint.
(function(root){
  const T=typeof module==='object'?require('./tempo'):root.Tempo;
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const P=typeof module==='object'?require('./playbook'):root.Playbook;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const player=n=>Number.isInteger(n)&&n>=1&&n<=7;
  const positive=n=>Number.isSafeInteger(n)&&n>0;
  const direct=f=>!!f&&(f.source===undefined||f.source==='live'||f.source==='observed')&&
    !f.replay&&!f.held&&!f.roundHeld&&!f.manual&&!f.fromPaste&&!f.preview&&
    !f.combat&&!f.draft&&!f.rolling&&!f.obscured&&!f.lineupPage&&!f.seasonMismatch&&!f.finished&&!f.choices?.length;
  const layout=f=>positive(f?.width)&&positive(f.height)?f.width+'x'+f.height:'';
  const empty=()=>({observed:'',available:false,stars:[],cells:[]});
  const project=(x,y)=>P.occupiedCells({pieces:[['',null,0,x,y]]})[0];
  // Frames carry integer permille coordinates, not the original bar pixels.
  // Two reads on a boundary still cannot establish a reliable cell.
  function steady(x,y,width,height,at=project(x,y)){
    if(!at||!Number.isInteger(x)||!Number.isInteger(y)||!positive(width)||!positive(height))return false;
    const dx=Math.ceil(1000/width),dy=Math.ceil(1000/height);
    return [[x-dx,y],[x+dx,y],[x,y-dy],[x,y+dy]].every(([a,b])=>{
      const point=project(a,b);
      return point&&point[0]===at[0]&&point[1]===at[1];
    });
  }

  function frameCells(db,f){
    const board={units:f.units||[],pieces:E.readPieces(db,f.pieces)};
    const field=board.pieces.filter(p=>p[1]==null);
    if(Rules.formConflict(db,field.map(p=>p[0])))return {pieces:[],fieldSize:field.length,cells:[]};
    const cells=new Map(),stars=new Map(),between=[];
    for(const p of field){
      const id=p[0],star=E.verifiedStar(p,board);
      const known=star&&Number.isInteger(p[5])&&p[5]<=100&&db.heroes.some(h=>h.id===id);
      // Occupancy is projected by the same rule as a deployment. An unknown
      // piece, two bars in one cell or a bar between cells prevents a layout.
      const point=project(p[3],p[4]);
      if(!point){
        // A printed name and a clear star are still useful while a piece is
        // moving between hexes. This observation can never establish a cell.
        if(known&&p[5]>=95&&p[3]>=215&&p[3]<=795&&p[4]>=275&&p[4]<=565)
          between.push({id,star,confidence:p[5]});
        continue;
      }
      const [row,col]=point;
      const key=row*10+col;
      if(!known||cells.has(key)){cells.set(key,null);continue;}
      const stable=steady(p[3],p[4],f.width,f.height,point);
      cells.set(key,stable||p[5]>=95?{id,row,col,star,confidence:p[5],stable}:null);
    }
    for(const cell of cells.values())if(cell?.stable)stars.set(cell.id,Math.max(cell.star,stars.get(cell.id)||0));
    const complete=field.length>0&&field.length<=12&&field.length===cells.size&&cells.size===stars.size;
    const pieces=[...cells.values()].filter(Boolean).concat(between);
    return {pieces,fieldSize:field.length,cells:complete?pieces.map(({id,row,col,star})=>({id,row,col,star})).sort((a,b)=>a.row-b.row||a.col-b.col):[]};
  }

  // Describe two visible bars on this screen only. Neither player identity
  // nor the orientation used in combat can be read from their coordinates.
  // Keep this out of the evidence cache, including on the next own board.
  function screenPair(db,f){
    if(!direct(f)||f.source!=null&&f.source!=='live'||f.match!==true||f.scout!==true||
      !T.turn(f.round)||!layout(f)||f.width<1280||f.width>4096||
      Math.abs(f.width*9-f.height*16)>f.height*16/100||
      !Array.isArray(f.units)||!Array.isArray(f.pieces))return '';
    const field=f.pieces.filter(p=>p.slot==null);
    if(field.length<2||field.length>12)return '';
    const sides=[[],[]];
    for(const p of frameCells(db,f).pieces){
      // Do not settle a star by repetition across anonymous views. Only
      // use the two outer columns, well away from the screen centre.
      if(!p.stable||p.star<2||p.confidence<95||p.col>2&&p.col<6)continue;
      const bars=field.filter(b=>b.name===p.id),bar=bars[0];
      if(bars.length!==1||bar.slot!==null||Math.abs(bar.x-500)<80)continue;
      // Another moving bar may be just outside the cell projection.
      if(field.some(b=>b!==bar&&Math.abs(bar.x-b.x)<=24&&Math.abs(bar.y-b.y)<=24))continue;
      const name=db.heroes.find(h=>h.id===p.id)?.name;
      if(name)sides[p.col<=2?0:1].push({name,star:p.star});
    }
    const [left,right]=sides;
    if((left.length>=2)===(right.length>=2))return '';
    const pair=left.length>=2?left:right;
    pair.sort((a,b)=>b.star-a.star);
    if(pair[0].name===pair[1].name)return '';
    const label=p=>(p.star===3?'三星':'两星')+p.name;
    return '画面'+(pair===left?'左':'右')+'侧有'+label(pair[0])+'和'+label(pair[1]);
  }

  function tracker(){
    const players=new Map();
    let session=0,latest=null,turn=0;
    function clear(){players.clear();latest=null;}
    function reset(next){
      if(!positive(next)||next<=session)return false;
      clear();session=next;turn=0;
      return true;
    }
    function advance(s){
      if(!session||s?.session!==session)return false;
      const current=T.turn(s.round);
      if(!current||current<turn||!positive(s.atMs)||!s.layout||!direct(s)){
        clear();return false;
      }
      if(latest&&s.atMs<latest.atMs)return false;
      if(latest&&(turn!==current||s.layout!==latest.layout))clear();
      turn=current;
      for(const [id,obs] of players)if(s.atMs-obs.atMs>5000)players.delete(id);
      if(latest&&s.atMs-latest.atMs>5000)latest=null;
      return true;
    }
    function observe(db,f,s){
      if(!advance(s))return false;
      if(!direct(f)||!f.match||!f.scout||layout(f)!==s.layout||f.round!==s.round){clear();return false;}
      // Only a separate, same-frame owner check can issue a match-local token.
      // Current PC captures have no such owner signal and stay anonymous.
      const owner=s.identityVerified===true&&player(s.opponent)?s.opponent:null;
      const {pieces,cells,fieldSize}=frameCells(db,f);
      const sameView=owner?players.get(owner)===latest:!players.size;
      const repeat=latest&&sameView&&s.atMs>latest.atMs&&s.atMs-latest.atMs<=2500;
      const complete=cells.length>0&&s.fieldCount===cells.length;
      const sameBoard=repeat&&cells.length&&fieldSize===latest.fieldSize&&
        JSON.stringify(cells)===JSON.stringify(latest.cells);
      const stable=!!(owner&&sameBoard&&complete&&latest.complete);
      // Less certain matches need the exact same card, star and screen cell
      // on a second frame. Repetition never establishes the player's identity.
      const strong=new Map();
      for(const {id,row,col,star,confidence} of pieces){
        // Two anonymous players may share a carry in one corner. A changed
        // board or an unknown extra bar must break an uncertain read.
        if(confidence>=95||repeat&&(owner||sameBoard)&&latest.pieces.some(p=>p.stable&&p.id===id&&p.row===row&&p.col===col&&p.star===star))
          strong.set(id,Math.max(star,strong.get(id)||0));
      }
      const stars=[...strong].map(([id,star])=>({id,star}));
      latest={cells,pieces,stars,stable,complete,fieldSize,observed:s.round,layout:s.layout,atMs:s.atMs};
      if(owner)players.set(owner,latest);else players.clear();
      return stars.length?{observed:latest.observed,atMs:s.atMs,stars:stars.map(p=>({...p}))}:null;
    }
    function read(s){
      if(!advance(s)||!latest)return empty();
      const target=s.pairing,view=s.orientation;
      const obs=target?players.get(target.opponent):latest;
      if(!obs)return empty();
      const recent=p=>direct(p)&&p.source==='observed'&&p.session===session&&p.layout===s.layout&&
        p.round===s.round&&positive(p.atMs)&&p.atMs>=obs.atMs&&p.atMs<=s.atMs;
      const available=!!(obs.stable&&recent(target)&&target.confirmed===true&&recent(view)&&
        view.opponent===target.opponent&&view.measured===true&&typeof view.flip==='boolean'&&
        typeof view.oddRight==='boolean');
      // Screen-space cells do not imply a combat orientation. A caller still
      // needs the measured flip/stagger and fresh own occupancy for a move.
      return {observed:obs.observed,atMs:obs.atMs,available,
        stars:obs.stars.map(p=>({...p})),cells:available?obs.cells.map(p=>({...p})):[]};
    }
    return {read,observe,clear,reset};
  }
  const api={tracker,layout,steady,screenPair};
  if(typeof module==='object')module.exports=api;else root.ScoutCells=api;
})(globalThis);
