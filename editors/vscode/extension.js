const vscode = require("vscode");
const {spawn} = require("node:child_process");

function activate(context) {
    const collection = vscode.languages.createDiagnosticCollection("kalker");
    const jobs = new Map();
    const stop = key => {
        const job = jobs.get(key);
        if (!job) return;
        clearTimeout(job.timer);
        job.child?.kill();
        jobs.delete(key);
    };
    const check = document => {
        const key = document.uri.toString();
        stop(key);
        if (!vscode.workspace.isTrusted || document.languageId !== "kalker" || document.uri.scheme !== "file") return;
        const config = vscode.workspace.getConfiguration("kalker",document.uri);
        if (!config.get("diagnostics.enabled", true)) {collection.delete(document.uri);return;}
        const source = document.getText();
        if (Buffer.byteLength(source) > 1024*1024) {collection.delete(document.uri);return;}
        const version = document.version;
        const job = {};
        jobs.set(key,job);
        job.timer=setTimeout(()=>{
            if(jobs.get(key)!==job) return;
            let response="";
            const program=config.get("executable", "kalker");
            // Do not invoke a shell or open scripts/writable workspaces.
            const child=spawn(program,["--editor-check"],{shell:false,windowsHide:true,stdio:["pipe","pipe","ignore"]});
            job.child=child;
            const deadline=setTimeout(()=>child.kill(),2500);
            child.on("error",()=>{clearTimeout(deadline); if(jobs.get(key)===job){jobs.delete(key);collection.delete(document.uri);}});
            child.stdin.on("error",()=>{});
            child.stdout.setEncoding("utf8");
            child.stdout.on("data",chunk=>{
                response+=chunk;
                if(response.length > 65536) child.kill();
            });
            child.on("close",code=>{
                clearTimeout(deadline);
                if(jobs.get(key)!==job||version!==document.version) return;
                jobs.delete(key);
                if(code!==0){collection.delete(document.uri);return;}
                try {
                    const {diagnostics}=JSON.parse(response);
                    const entries=(diagnostics||[]).slice(0,20).map(item=>{
                        const n=Math.max(0,Math.min(document.lineCount-1,Number(item.line)||0));
                        const line=document.lineAt(n);
                        const c=Math.max(0,Math.min(line.text.length, Number(item.column)||0));
                        const end=Math.min(c+1,line.text.length);
                        const d=new vscode.Diagnostic(new vscode.Range(n,c,n,end),String(item.message),vscode.DiagnosticSeverity.Error);
                        d.source="Kalker";d.code=item.code;return d;
                    });
                    collection.set(document.uri,entries);
                }catch{collection.delete(document.uri);}
            });
            child.stdin.end(source);
        },180);
    };
    context.subscriptions.push(collection,
        vscode.workspace.onDidOpenTextDocument(check),
        vscode.workspace.onDidChangeTextDocument(event=>check(event.document)),
        vscode.workspace.onDidCloseTextDocument(doc=>{stop(doc.uri.toString());collection.delete(doc.uri);}),
        vscode.workspace.onDidChangeConfiguration(event=>{
            if(event.affectsConfiguration("kalker")) vscode.workspace.textDocuments.forEach(check);
        }),
        {dispose(){for(const key of jobs.keys()) stop(key);}}
    );
    vscode.workspace.textDocuments.forEach(check);
}

exports.activate=activate;
