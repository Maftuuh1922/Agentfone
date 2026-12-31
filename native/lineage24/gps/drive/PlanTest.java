package dev.gawai.gps;
public class PlanTest {
    public static void main(String[] args) {
        Plan line = new Plan(new double[]{1,179,3,-179,120,5}, false);
        assert line.timeline(0)==0 && line.timeline(119999)==0;
        assert line.timeline(120000)==1 && line.timeline(125000)==2;
        assert Math.abs(line.route.at(60)[1])==180;
        Plan fixed = new Plan(new double[]{-6.2,106.81,0,0,15,4}, true);
        assert fixed.route.at(12)[0]==-6.2 && fixed.route.at(12)[1]==106.81;
        for (double t:new double[]{0,121,Double.NaN,Double.POSITIVE_INFINITY,-1}){
            try{new Plan(new double[]{0,0,1,1,t,5},true);throw new AssertionError();}catch(IllegalArgumentException expected){}
        }
        for(double[] values:new double[][]{null,{}, {91,0,0,0,15,5},{0,0,0,0,15,0}}){
            try{new Plan(values,false);throw new AssertionError();}catch(IllegalArgumentException expected){}
        }
        System.out.println("Fixed point / moving route / final fix / deadline / invalid inputs OK");
    }
}
