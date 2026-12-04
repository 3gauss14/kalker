const [topic = 'linear', seedInput = '42', countInput = '5', flag, problemInput, hintInput, ...extra] = process.argv.slice(2);
let state = Number(seedInput);
const count = Number(countInput);
const problem = Number(problemInput);
const hint = Number(hintInput);
const validProblem = Number.isInteger(problem) && problem >= 1 && problem <= count;
const mode = flag === '--hint' && validProblem && [1,2,3].includes(hint) ? 'hint'
    : flag === '--answer' && validProblem && hintInput === undefined ? 'answer'
    : flag === '--checks' && problemInput === undefined ? 'checks'
    : flag === undefined ? 'questions' : undefined;
if (!['linear','calculus','number-theory','combinatorics'].includes(topic) ||
    !/^\d+$/.test(seedInput) || !Number.isInteger(state) || state < 0 || state > 0xffffffff ||
    !/^\d+$/.test(countInput) || !Number.isInteger(count) || count < 1 || count > 100 ||
    !mode || extra.length > 0) {
    console.error('usage: node scripts/make-exercises.mjs linear|calculus|number-theory|combinatorics [uint32 seed] [1–100] [--hint problem 1|2|3 | --answer problem | --checks]');
    process.exit(2);
}
const seed = state;
function draw(lo, hi) {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return lo + state % (hi - lo + 1);
}
function gcd(a,b){while(b) [a,b]=[b,a%b]; return a;}
function choose(n,k){let r=1;for(let i=1;i<=k;i++)r=r*(n-i+1)/i;return r;}
function emit(i, question, answer, assertion, steps) {
    if (mode === 'questions') {
        console.log(`# ${i}. ${question}`);
    } else if (mode === 'checks') {
        console.log(`# ${i}. ${question} Expected: ${answer}.\n${assertion};`);
    } else if (i === problem) {
        console.log(question);
        if (mode === 'hint') console.log(`Hint ${hint}: ${steps[hint-1]}`);
        if (mode === 'answer') console.log(`Solution: ${answer}`);
    }
}
if (mode === 'questions' || mode === 'checks') {
    console.log(`# Kalker exercise sheet: ${topic}, seed ${seed}`);
    if (mode === 'questions') {
        console.log('# Use --hint PROBLEM LEVEL (1–3) for one hint or --answer PROBLEM to reveal an answer.');
    } else {
        console.log('# Answer checks requested. Run with kalker --run.');
    }
}
for(let i=1;i<=count;i++){
    if(topic==='linear'){
        const d=draw(1,8), e=draw(-4,4), x=draw(-8,8), y=draw(-8,8);
        const expr=`linsolve([1,${e};0,${d}],[${x+e*y},${d*y}])`;
        emit(i,`Solve ${expr}.`,`(${x},${y})`,`assert(linresidual([1,${e};0,${d}],${expr},[${x+e*y},${d*y}])<1e-10)`,[
            'The lower row contains only one unknown.', 'Divide that row by its diagonal coefficient.', 'Substitute that value of y into the upper row and isolate x.',
        ]);
    }else if(topic==='calculus'){
        const a=draw(-9,9), b=draw(-9,9);
        emit(i,`Integrate (${a})x+(${b}) from 0 to 1.`,`${a}/2+${b}`,`assert(abs(integrate(0,1,(${a})*x+(${b}),dx)-(${a}/2+${b}))<1e-8)`,[
            'Split the integral using linearity.', 'Use x²/2 and x as the two primitive functions.', 'Subtract the value at the lower endpoint from the value at the upper endpoint.',
        ]);
    }else if(topic==='number-theory'){
        const a=draw(2,999), b=draw(2,999);
        emit(i,`Find the GCD of ${a} and ${b}.`,gcd(a,b),`assert(gcd(${a},${b})=${gcd(a,b)})`,[
            'Use Euclid’s algorithm.', 'Replace the larger number with its remainder modulo the smaller.', 'The last nonzero remainder before a zero step is the GCD.',
        ]);
    }else{
        const n=draw(3,12), k=draw(1,n-1);
        emit(i,`Choose ${k} objects from ${n}, ignoring order.`,choose(n,k),`assert(nCr(${n},${k})=${choose(n,k)})`,[
            'First count ordered choices without repeating a selected object.', 'Each unordered choice appeared k! times.', 'Divide the falling factorial n(n−1)…(n−k+1) by k!.',
        ]);
    }
}
if (mode === 'checks') console.log('true');
